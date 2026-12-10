// SPDX-License-Identifier: GPL-3.0-or-later

#include "osrp/device.hpp"

#include <algorithm>
#include <cstdio>
#include <utility>

namespace osrp {

namespace {

constexpr uint32_t kMajor = 1;

const char* level_text(Level level) {
  return level == Level::High ? "H" : "L";
}

bool parse_level(std::string_view text, Level& level) {
  if (text == "H") {
    level = Level::High;
    return true;
  }
  if (text == "L") {
    level = Level::Low;
    return true;
  }
  return false;
}

/// A decimal number up to `max`.
bool parse_number(std::string_view text, uint64_t max, uint64_t& value) {
  if (text.empty() || text.size() > 20) return false;
  uint64_t result = 0;
  for (char c : text) {
    if (c < '0' || c > '9') return false;
    const uint64_t digit = static_cast<uint64_t>(c - '0');
    if (result > (max - digit) / 10) return false;
    result = result * 10 + digit;
  }
  value = result;
  return true;
}

bool parse_pin(std::string_view text, uint8_t& pin) {
  uint64_t value = 0;
  if (!parse_number(text, 64, value) || value < 1) return false;
  pin = static_cast<uint8_t>(value);
  return true;
}

/// Splits `key=value`; `false` for a field without `=`.
bool key_value(std::string_view field, std::string_view& key, std::string_view& value) {
  const std::size_t eq = field.find('=');
  if (eq == std::string_view::npos) return false;
  key = field.substr(0, eq);
  value = field.substr(eq + 1);
  return true;
}

std::string hex(uint64_t value, int digits) {
  static const char kHex[] = "0123456789ABCDEF";
  std::string text;
  for (int shift = (digits - 1) * 4; shift >= 0; shift -= 4) {
    text.push_back(kHex[(value >> shift) & 0xF]);
  }
  return text;
}

std::string checksum_text(uint16_t checksum) {
  return checksum == 0 ? "0" : hex(checksum, 4);
}

std::vector<std::string> split_words(std::string_view text) {
  std::vector<std::string> words;
  std::size_t start = 0;
  while (start <= text.size()) {
    const std::size_t space = text.find(' ', start);
    const std::size_t end = space == std::string_view::npos ? text.size() : space;
    if (end > start) words.emplace_back(text.substr(start, end - start));
    if (space == std::string_view::npos) break;
    start = space + 1;
  }
  return words;
}

}  // namespace

uint16_t config_checksum(std::string_view text) {
  return text.empty() ? 0 : crc16(text);
}

Device::Device(Identity identity, std::vector<PinInfo> pins, Hardware& hardware, Storage* storage)
    : identity_(std::move(identity)), pins_(std::move(pins)), hardware_(hardware), storage_(storage) {}

// ---------------------------------------------------------------------------
// Start, connection, lines

void Device::begin(Micros now) {
  last_host_line_ = now;
  if (storage_ == nullptr) return;
  std::string stored;
  if (storage_->load("name", stored) && stored.size() <= kMaxName) name_ = stored;
  if (!storage_->load("cfg", stored)) return;
  Config config;
  std::size_t start = 0;
  while (start < stored.size()) {
    const std::size_t end = stored.find('\n', start);
    if (end == std::string::npos) break;
    if (add_line(config, split_words(std::string_view(stored).substr(start, end - start))) !=
        nullptr) {
      return;  // A configuration that no longer fits is not used.
    }
    start = end + 1;
  }
  if (check(config) != nullptr) return;
  apply(std::move(config), true, now);
}

void Device::opened(Micros now) {
  open_ = true;
  session_ = false;
  last_command_ = 0;
  last_answer_.clear();
  last_tick_ = now;
  send(Kind::Tick, 0, {std::to_string(now)});
}

void Device::closed(Micros) {
  open_ = false;
  session_ = false;
  last_command_ = 0;
  last_answer_.clear();
  output_.clear();
}

void Device::receive(std::string_view text, Micros now) {
  if (!text.empty() && text.back() == '\r') text.remove_suffix(1);
  Line line;
  const LineError error = Line::parse(text, line);
  if (error != LineError::None) {
    // Boot messages and noise land here too; a wrong checksum is dropped
    // as the specification says.
    if (error != LineError::Empty) log("debug", std::string("dropped a line: ") + error_code(error));
    return;
  }
  last_host_line_ = now;
  switch (line.kind) {
    case Kind::Ack:
      acknowledge(line.number, now);
      send_events(now);
      return;
    case Kind::Nack:
      if (session_ && line.number > acked_) {
        sent_upto_ = std::min(line.number - 1, last_seq_);
        send_events(now);
      }
      return;
    case Kind::Command:
      break;
    default:
      return;  // Not for the device.
  }
  const bool hello = line.fields[0] == "HELLO";
  if (!hello && line.number == last_command_ && !last_answer_.empty()) {
    for (const std::string& answer : last_answer_) output_ += answer + "\n";
    return;
  }
  Answer answer = command(line.fields, now);
  last_command_ = line.number;
  last_answer_.clear();
  for (auto& data : answer.data) {
    Line reply{Kind::Response, line.number, std::move(data)};
    last_answer_.push_back(reply.encode());
  }
  Line final{Kind::Response, line.number, std::move(answer.final)};
  last_answer_.push_back(final.encode());
  for (const std::string& reply : last_answer_) output_ += reply + "\n";
  // Events after the answer, e.g. those a START asked for.
  send_events(now);
}

void Device::poll(Micros now) {
  for (Input& input : config_.inputs) {
    if (input.pending && now >= input.last_edge && now - input.last_edge >= input.debounce_us) {
      commit(input, now);
    }
  }
  const uint32_t watchdog = config_.watchdog_ms;
  if (watchdog != 0 && !safe_ && !config_.outputs.empty() &&
      now - last_host_line_ >= static_cast<Micros>(watchdog) * 1000) {
    log("warn", "no word from the host: outputs safe");
    enter_safe_state();
    // A host that goes on after the break learns when the power went.
    push_event("SAFE " + std::to_string(now), now);
  }
  if (session_ && acked_ < sent_upto_ && now - ack_wait_since_ >= kResendAfter) {
    sent_upto_ = acked_;
    ack_wait_since_ = now;
  }
  send_events(now);
  if (open_ && now - last_tick_ >= kTickEvery) {
    last_tick_ = now;
    send(Kind::Tick, 0, {std::to_string(now)});
  }
}

std::string Device::take_output() {
  std::string taken;
  taken.swap(output_);
  return taken;
}

std::vector<uint8_t> Device::input_pins() const {
  std::vector<uint8_t> pins;
  for (const Input& input : config_.inputs) pins.push_back(input.pin);
  return pins;
}

// ---------------------------------------------------------------------------
// Commands

Device::Answer Device::command(const std::vector<std::string>& words, Micros now) {
  const std::string& word = words[0];
  auto ok = [](std::vector<std::string> fields = {}) {
    fields.insert(fields.begin(), "OK");
    return Answer{{}, std::move(fields)};
  };
  auto err = [](const char* code) { return Answer{{}, {"ERR", code}}; };
  if (word == "HELLO") return hello(words);
  if (word == "CAPS") {
    Answer answer = ok();
    answer.data.push_back({"CAP", "io"});
    if (storage_ != nullptr) answer.data.push_back({"CAP", "persist"});
    return answer;
  }
  if (word == "PINS") {
    Answer answer = ok();
    for (const PinInfo& pin : pins_) {
      std::string caps;
      auto add = [&caps](bool has, const char* cap) {
        if (!has) return;
        if (!caps.empty()) caps += ",";
        caps += cap;
      };
      add(pin.in, "in");
      add(pin.out, "out");
      add(pin.pullup, "pullup");
      add(pin.pulldown, "pulldown");
      answer.data.push_back({"PIN", std::to_string(pin.id), pin.label, caps});
    }
    return answer;
  }
  if (word == "CFG") return configure(words, now);
  if (word == "START") return start(words, now);
  if (word == "OUT") return out(words, now);
  if (word == "RELEASE") return release_outputs(words, now);
  if (word == "IO") return io();
  if (word == "PING" || word == "TIME") return ok({std::to_string(now)});
  if (word == "NAME") return set_name(words);
  if (word == "BYE") {
    session_ = false;
    enter_safe_state();
    return ok();
  }
  return err("unknown_command");
}

Device::Answer Device::hello(const std::vector<std::string>& words) {
  uint64_t major = 0;
  if (words.size() < 2 || !parse_number(words[1], 0xFFFF, major)) {
    return Answer{{}, {"ERR", "bad_args"}};
  }
  if (major != kMajor) return Answer{{}, {"ERR", "unsupported"}};
  // A new session: no events until START.
  session_ = false;
  return Answer{{},
                {"OK", std::string("proto=") + kProto, "fw=" + identity_.firmware,
                 "board=" + identity_.board, "uid=" + identity_.uid, "name=" + name_,
                 "boot=" + hex(identity_.boot, 8), "cfg=" + checksum_text(config_.checksum),
                 "last=" + std::to_string(last_seq_)}};
}

Device::Answer Device::configure(const std::vector<std::string>& words, Micros now) {
  auto err = [](const char* code) { return Answer{{}, {"ERR", code}}; };
  if (words.size() < 2) return err("bad_args");
  const std::string& what = words[1];
  if (what == "BEGIN") {
    collecting_ = Config{};
    return Answer{{}, {"OK"}};
  }
  if (what == "CLEAR") {
    collecting_.reset();
    apply(Config{}, false, now);
    if (storage_ != nullptr) storage_->erase("cfg");
    return Answer{{}, {"OK"}};
  }
  if (what == "END") {
    if (!collecting_) return err("not_configured");
    bool save = false;
    for (std::size_t i = 2; i < words.size(); ++i) {
      std::string_view key, value;
      if (key_value(words[i], key, value) && key == "save") save = value == "1";
    }
    if (save && storage_ == nullptr) return err("unsupported");
    Config config = std::move(*collecting_);
    collecting_.reset();
    if (const char* problem = check(config)) return err(problem);
    config.checksum = osrp::config_checksum(config.text);
    if (save && !storage_->save("cfg", config.text)) return err("storage");
    apply(std::move(config), false, now);
    return Answer{{}, {"OK", "cfg=" + checksum_text(config_.checksum)}};
  }
  if (!collecting_) return err("not_configured");
  const std::vector<std::string> line(words.begin() + 1, words.end());
  if (const char* problem = add_line(*collecting_, line)) return err(problem);
  return Answer{{}, {"OK"}};
}

const char* Device::add_line(Config& config, const std::vector<std::string>& words) const {
  if (words.empty()) return "bad_args";
  const std::string& what = words[0];
  std::string text;
  for (std::size_t i = 0; i < words.size(); ++i) {
    if (i > 0) text += " ";
    text += words[i];
  }
  if (what == "IN") {
    uint8_t id = 0;
    if (words.size() < 2 || !parse_pin(words[1], id)) return "bad_args";
    const PinInfo* info = pin(id);
    if (info == nullptr) return "no_such_pin";
    if (!info->in) return "pin_cannot";
    Input input{id, Pull::None, 0, Level::Low, Level::Low, false, false, 0, 0};
    for (std::size_t i = 2; i < words.size(); ++i) {
      std::string_view key, value;
      if (!key_value(words[i], key, value)) return "bad_args";
      if (key == "pull") {
        if (value == "up") {
          if (!info->pullup) return "pin_cannot";
          input.pull = Pull::Up;
        } else if (value == "down") {
          if (!info->pulldown) return "pin_cannot";
          input.pull = Pull::Down;
        } else if (value == "none") {
          input.pull = Pull::None;
        } else {
          return "bad_args";
        }
      } else if (key == "debounce") {
        uint64_t debounce = 0;
        if (!parse_number(value, 10'000'000, debounce)) return "bad_args";
        input.debounce_us = static_cast<uint32_t>(debounce);
      }
    }
    config.inputs.push_back(input);
  } else if (what == "OUT") {
    uint8_t id = 0;
    if (words.size() < 2 || !parse_pin(words[1], id)) return "bad_args";
    const PinInfo* info = pin(id);
    if (info == nullptr) return "no_such_pin";
    if (!info->out) return "pin_cannot";
    Level init = Level::Low;
    std::optional<Level> safe;
    for (std::size_t i = 2; i < words.size(); ++i) {
      std::string_view key, value;
      if (!key_value(words[i], key, value)) return "bad_args";
      Level level;
      if (key == "init") {
        if (!parse_level(value, level)) return "bad_args";
        init = level;
      } else if (key == "safe") {
        if (!parse_level(value, level)) return "bad_args";
        safe = level;
      }
    }
    config.outputs.push_back(Output{id, init, safe.value_or(init), init, false, init, 0});
  } else if (what == "LINK") {
    uint8_t in = 0, out = 0;
    if (words.size() < 3 || !parse_pin(words[1], in) || !parse_pin(words[2], out)) {
      return "bad_args";
    }
    Link link{in, out, Level::Low, Level::Low, true};
    bool has_when = false, has_set = false;
    for (std::size_t i = 3; i < words.size(); ++i) {
      std::string_view key, value;
      if (!key_value(words[i], key, value)) return "bad_args";
      if (key == "when") {
        if (!parse_level(value, link.when)) return "bad_args";
        has_when = true;
      } else if (key == "set") {
        if (!parse_level(value, link.set)) return "bad_args";
        has_set = true;
      } else if (key == "mode") {
        if (value == "latch") {
          link.latch = true;
        } else if (value == "follow") {
          link.latch = false;
        } else {
          return "bad_args";
        }
      }
    }
    if (!has_when || !has_set) return "bad_args";
    config.links.push_back(link);
  } else if (what == "WATCHDOG") {
    uint64_t ms = 0;
    if (words.size() < 2 || !parse_number(words[1], 3'600'000, ms)) return "bad_args";
    config.watchdog_ms = static_cast<uint32_t>(ms);
  } else {
    return "bad_args";
  }
  config.text += text + "\n";
  return nullptr;
}

const char* Device::check(const Config& config) const {
  std::vector<uint8_t> used;
  auto claim = [&used](uint8_t pin) {
    if (std::find(used.begin(), used.end(), pin) != used.end()) return false;
    used.push_back(pin);
    return true;
  };
  for (const Input& input : config.inputs) {
    if (!claim(input.pin)) return "pin_in_use";
  }
  for (const Output& output : config.outputs) {
    if (!claim(output.pin)) return "pin_in_use";
  }
  for (const Link& link : config.links) {
    const bool input = std::any_of(config.inputs.begin(), config.inputs.end(),
                                   [&](const Input& i) { return i.pin == link.input; });
    const bool output = std::any_of(config.outputs.begin(), config.outputs.end(),
                                    [&](const Output& o) { return o.pin == link.output; });
    if (!input || !output) return "not_configured";
  }
  return nullptr;
}

void Device::apply(Config config, bool safe, Micros now) {
  // Pins no longer used float again.
  for (const Input& old : config_.inputs) hardware_.release(old.pin);
  for (const Output& old : config_.outputs) hardware_.release(old.pin);
  config.checksum = osrp::config_checksum(config.text);
  config_ = std::move(config);
  safe_ = safe;
  for (Output& output : config_.outputs) hardware_.make_output(output.pin, level_of(output));
  for (Input& input : config_.inputs) {
    hardware_.make_input(input.pin, input.pull);
    input.reported = input.raw = hardware_.read(input.pin);
    input.pending = false;
    input.bounced = false;
    input.first_edge = input.last_edge = now;
  }
}

Device::Answer Device::start(const std::vector<std::string>& words, Micros now) {
  uint64_t from = last_seq_ + 1ULL;
  for (std::size_t i = 1; i < words.size(); ++i) {
    std::string_view key, value;
    if (key_value(words[i], key, value) && key == "from") {
      if (!parse_number(value, 0xFFFFFFFFull, from) || from < 1) {
        return Answer{{}, {"ERR", "bad_args"}};
      }
    }
  }
  const uint64_t oldest = buffer_.empty() ? last_seq_ + 1ULL : buffer_.front().seq;
  uint64_t lost = 0;
  if (from < oldest) {
    lost = oldest - from;
    from = oldest;
  }
  if (from > last_seq_ + 1ULL) from = last_seq_ + 1ULL;
  // Everything before `from` counts as acknowledged.
  acknowledge(static_cast<uint32_t>(from - 1), now);
  sent_upto_ = static_cast<uint32_t>(from - 1);
  session_ = true;
  ack_wait_since_ = now;
  Answer answer;
  for (const Input& input : config_.inputs) {
    answer.data.push_back({"LEVEL", std::to_string(input.pin), level_text(input.reported)});
  }
  answer.final = {"OK"};
  if (lost > 0) answer.final.push_back("lost=" + std::to_string(lost));
  return answer;
}

Device::Answer Device::out(const std::vector<std::string>& words, Micros now) {
  std::vector<std::pair<Output*, Level>> changes;
  for (std::size_t i = 1; i < words.size(); ++i) {
    std::string_view key, value;
    uint8_t id = 0;
    Level level;
    if (!key_value(words[i], key, value) || !parse_pin(key, id) || !parse_level(value, level)) {
      return Answer{{}, {"ERR", "bad_args"}};
    }
    Output* target = output(id);
    if (target == nullptr) return Answer{{}, {"ERR", "not_configured"}};
    changes.emplace_back(target, level);
  }
  if (changes.empty()) return Answer{{}, {"ERR", "bad_args"}};
  for (auto& [target, level] : changes) target->wanted = level;
  // The host is there: the safe state is over.
  safe_ = false;
  for (Output& o : config_.outputs) drive(o);
  (void)now;
  return Answer{{}, {"OK"}};
}

Device::Answer Device::release_outputs(const std::vector<std::string>& words, Micros now) {
  std::vector<Output*> targets;
  for (std::size_t i = 1; i < words.size(); ++i) {
    uint8_t id = 0;
    if (!parse_pin(words[i], id)) return Answer{{}, {"ERR", "bad_args"}};
    Output* target = output(id);
    if (target == nullptr) return Answer{{}, {"ERR", "not_configured"}};
    targets.push_back(target);
  }
  for (Output* target : targets) unhold(*target, now);
  return Answer{{}, {"OK"}};
}

Device::Answer Device::io() const {
  Answer answer;
  std::vector<std::pair<uint8_t, Level>> levels;
  for (const Input& input : config_.inputs) levels.emplace_back(input.pin, input.reported);
  for (const Output& o : config_.outputs) levels.emplace_back(o.pin, level_of(o));
  std::sort(levels.begin(), levels.end());
  for (const auto& [pin, level] : levels) {
    answer.data.push_back({"LEVEL", std::to_string(pin), level_text(level)});
  }
  answer.final = {"OK"};
  return answer;
}

Device::Answer Device::set_name(const std::vector<std::string>& words) {
  if (storage_ == nullptr) return Answer{{}, {"ERR", "unsupported"}};
  if (words.size() != 2 || words[1].size() > kMaxName) return Answer{{}, {"ERR", "bad_args"}};
  if (!storage_->save("name", words[1])) return Answer{{}, {"ERR", "storage"}};
  name_ = words[1];
  return Answer{{}, {"OK"}};
}

// ---------------------------------------------------------------------------
// Pins, inputs and links

const PinInfo* Device::pin(uint8_t id) const {
  for (const PinInfo& info : pins_) {
    if (info.id == id) return &info;
  }
  return nullptr;
}

Device::Input* Device::input(uint8_t pin) {
  for (Input& i : config_.inputs) {
    if (i.pin == pin) return &i;
  }
  return nullptr;
}

Device::Output* Device::output(uint8_t pin) {
  for (Output& o : config_.outputs) {
    if (o.pin == pin) return &o;
  }
  return nullptr;
}

const Device::Output* Device::output(uint8_t pin) const {
  for (const Output& o : config_.outputs) {
    if (o.pin == pin) return &o;
  }
  return nullptr;
}

Level Device::level_of(const Output& o) const {
  if (o.held) return o.held_level;
  return safe_ ? o.safe : o.wanted;
}

void Device::drive(Output& o) {
  hardware_.write(o.pin, level_of(o));
}

void Device::edge(uint8_t pin, Level level, Micros at) {
  Input* target = input(pin);
  if (target == nullptr) return;
  const Micros previous_edge = target->last_edge;
  target->raw = level;
  target->last_edge = at;
  if (level == target->reported) {
    // Back where it was before the change settled: a pulse too short, or
    // a bounce of a change that goes on.
    target->bounced = target->pending;
    target->pending = false;
    return;
  }
  if (!target->pending) {
    target->pending = true;
    // A change that bounced back within the debounce time began at its
    // first edge.
    const bool resumed = target->bounced && at - previous_edge < target->debounce_us;
    if (!resumed) target->first_edge = at;
    target->bounced = false;
  }
  if (target->debounce_us == 0) commit(*target, at);
}

void Device::commit(Input& in, Micros now) {
  in.pending = false;
  in.bounced = false;
  in.reported = in.raw;
  push_event("IN " + std::to_string(in.pin) + " " + level_text(in.reported) + " " +
                 std::to_string(in.first_edge),
             now);
  for (std::size_t index = 0; index < config_.links.size(); ++index) {
    const Link& link = config_.links[index];
    if (link.input != in.pin) continue;
    if (in.reported == link.when) {
      hold(index, now);
    } else if (!link.latch) {
      Output* target = output(link.output);
      if (target != nullptr && target->held && target->holder == index) unhold(*target, now);
    }
  }
}

void Device::hold(std::size_t index, Micros now) {
  const Link& link = config_.links[index];
  Output* target = output(link.output);
  if (target == nullptr || target->held) return;
  target->held = true;
  target->held_level = link.set;
  target->holder = index;
  drive(*target);
  push_event("LINK " + std::to_string(target->pin) + " held " + std::to_string(now), now);
}

void Device::unhold(Output& o, Micros now) {
  if (!o.held) return;
  o.held = false;
  drive(o);
  push_event("LINK " + std::to_string(o.pin) + " released " + std::to_string(now), now);
}

void Device::enter_safe_state() {
  safe_ = true;
  for (Output& o : config_.outputs) drive(o);
}

// ---------------------------------------------------------------------------
// Events

void Device::push_event(std::string text, Micros now) {
  if (buffer_.size() + (lost_ > 0 ? 1 : 0) >= kBufferSize) {
    // Full: the events the host still needs stay; new ones are counted.
    ++lost_;
    return;
  }
  if (lost_ > 0) {
    buffer_.push_back(Event{++last_seq_, "LOST " + std::to_string(lost_) + " " + std::to_string(now)});
    lost_ = 0;
  }
  buffer_.push_back(Event{++last_seq_, std::move(text)});
  send_events(now);
}

void Device::send_events(Micros now) {
  if (!session_ || !open_) return;
  if (acked_ == sent_upto_) ack_wait_since_ = now;
  for (const Event& event : buffer_) {
    if (event.seq <= sent_upto_) continue;
    std::vector<std::string> fields = split_words(event.text);
    send(Kind::Event, event.seq, std::move(fields));
    sent_upto_ = event.seq;
  }
}

void Device::acknowledge(uint32_t seq, Micros now) {
  seq = std::min(seq, last_seq_);
  if (seq <= acked_) return;
  acked_ = seq;
  ack_wait_since_ = now;
  sent_upto_ = std::max(sent_upto_, acked_);
  while (!buffer_.empty() && buffer_.front().seq <= acked_) buffer_.pop_front();
  if (lost_ > 0 && buffer_.size() + 1 < kBufferSize) {
    buffer_.push_back(Event{++last_seq_, "LOST " + std::to_string(lost_) + " " + std::to_string(now)});
    lost_ = 0;
  }
}

void Device::send(Kind kind, uint32_t number, std::vector<std::string> fields) {
  if (!open_) return;
  Line line{kind, number, std::move(fields)};
  output_ += line.encode() + "\n";
}

void Device::log(const char* level, const std::string& text) {
  send(Kind::Log, 0, {level, text});
}

}  // namespace osrp
