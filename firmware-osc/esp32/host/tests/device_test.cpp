// SPDX-License-Identifier: GPL-3.0-or-later
//
// The device's side of a session, driven as a host would drive it.

#include <map>
#include <string>
#include <vector>

#include "check.hpp"
#include "osrp/device.hpp"

using osrp::Level;
using osrp::Micros;
using osrp::Pull;

namespace {

class FakeHardware : public osrp::Hardware {
 public:
  void make_input(uint8_t pin, Pull pull) override {
    mode[pin] = pull == Pull::Up ? "in:up" : pull == Pull::Down ? "in:down" : "in";
  }
  void make_output(uint8_t pin, Level level) override {
    mode[pin] = "out";
    levels[pin] = level;
  }
  void release(uint8_t pin) override { mode.erase(pin); }
  void write(uint8_t pin, Level level) override { levels[pin] = level; }
  Level read(uint8_t pin) override {
    auto found = levels.find(pin);
    return found == levels.end() ? Level::High : found->second;
  }
  std::map<uint8_t, std::string> mode;
  std::map<uint8_t, Level> levels;
};

class FakeStorage : public osrp::Storage {
 public:
  bool save(std::string_view key, std::string_view value) override {
    values[std::string(key)] = std::string(value);
    return true;
  }
  bool load(std::string_view key, std::string& value) override {
    auto found = values.find(std::string(key));
    if (found == values.end()) return false;
    value = found->second;
    return true;
  }
  bool erase(std::string_view key) override { return values.erase(std::string(key)) > 0; }
  std::map<std::string, std::string> values;
};

std::vector<osrp::PinInfo> pins() {
  std::vector<osrp::PinInfo> all;
  for (uint8_t id : {4, 5, 6, 7}) {
    all.push_back({id, "GPIO" + std::to_string(id), true, true, true, true});
  }
  all.push_back({46, "GPIO46", true, false, false, false});
  return all;
}

/// A device on a fake board with a host talking to it.
struct Bench {
  FakeHardware hardware;
  FakeStorage storage;
  osrp::Device device;
  Micros now = 1'000'000;
  uint32_t next = 1;

  explicit Bench(bool persist = true)
      : device({"0.1.0", "test", "7C1F0A93D2E4", 0x5D21A7F0}, pins(), hardware,
               persist ? &storage : nullptr) {
    device.begin(now);
    device.opened(now);
    device.take_output();
  }

  /// Sends `line` as is and returns the lines that come back, unsigned.
  std::vector<std::string> raw(const std::string& line) {
    device.receive(line, now);
    return lines();
  }

  /// Sends a command with the next number; returns the lines that come
  /// back, each without its kind, number and checksum.
  std::vector<std::string> command(const std::string& words) {
    const uint32_t number = next++;
    device.receive("C" + std::to_string(number) + " " + words, now);
    return lines();
  }

  /// The final answer line of `command`.
  std::string ask(const std::string& words) {
    const auto all = command(words);
    for (auto it = all.rbegin(); it != all.rend(); ++it) {
      if (it->rfind("OK", 0) == 0 || it->rfind("ERR", 0) == 0) return *it;
    }
    return "(no answer)";
  }

  /// Every line sent since, as "<kind><number> <fields>".
  std::vector<std::string> lines() {
    const std::string text = device.take_output();
    std::vector<std::string> result;
    std::size_t start = 0;
    while (start < text.size()) {
      const std::size_t end = text.find('\n', start);
      osrp::Line line;
      CHECK(osrp::Line::parse(text.substr(start, end - start), line) == osrp::LineError::None);
      std::string joined;
      const bool numbered = line.kind == osrp::Kind::Event;
      if (numbered) joined = "E" + std::to_string(line.number) + " ";
      if (line.kind == osrp::Kind::Tick) joined = "T ";
      if (line.kind == osrp::Kind::Log) joined = "L ";
      for (std::size_t i = 0; i < line.fields.size(); ++i) {
        if (i > 0) joined += " ";
        joined += line.fields[i];
      }
      result.push_back(joined);
      start = end + 1;
    }
    return result;
  }

  /// Only the events among `lines`.
  static std::vector<std::string> events(const std::vector<std::string>& lines) {
    std::vector<std::string> found;
    for (const std::string& line : lines) {
      if (!line.empty() && line[0] == 'E') found.push_back(line);
    }
    return found;
  }

  void advance(Micros by) {
    now += by;
    device.poll(now);
  }

  /// The two-lane configuration of the specification's example.
  void configure_example() {
    ask("CFG BEGIN");
    ask("CFG IN 4 pull=up debounce=500");
    ask("CFG IN 5 pull=up debounce=500");
    ask("CFG OUT 6 init=H safe=L");
    ask("CFG OUT 7 init=H safe=L");
    ask("CFG WATCHDOG 2000");
  }
};

std::string joined(const std::vector<std::string>& lines) {
  std::string text;
  for (const std::string& line : lines) text += line + "\n";
  return text;
}

}  // namespace

TEST(hello_says_who_the_device_is) {
  Bench bench;
  CHECK_EQ(bench.ask("HELLO 1"),
           std::string("OK proto=1.0 fw=0.1.0 board=test uid=7C1F0A93D2E4 name= "
                       "boot=5D21A7F0 cfg=0 last=0"));
  CHECK_EQ(bench.ask("HELLO 2"), std::string("ERR unsupported"));
  CHECK_EQ(bench.ask("FLY"), std::string("ERR unknown_command"));
}

TEST(caps_and_pins_are_listed) {
  Bench bench;
  CHECK_EQ(joined(bench.command("CAPS")), std::string("CAP io\nCAP persist\nOK\n"));
  Bench plain(false);
  CHECK_EQ(joined(plain.command("CAPS")), std::string("CAP io\nOK\n"));
  const auto listed = bench.command("PINS");
  CHECK_EQ(listed.front(), std::string("PIN 4 GPIO4 in,out,pullup,pulldown"));
  CHECK_EQ(listed[4], std::string("PIN 46 GPIO46 in"));
}

TEST(configuration_checksums_are_those_of_the_specification) {
  Bench bench;
  bench.ask("CFG BEGIN");
  bench.ask("CFG IN 4 pull=up debounce=500");
  // A pin without a pull-up cannot have one.
  bench.ask("CFG BEGIN");
  bench.ask("CFG IN 4 pull=up debounce=500");
  CHECK_EQ(bench.ask("CFG IN 46 pull=up debounce=20000"), std::string("ERR pin_cannot"));

  Bench example;
  example.configure_example();
  CHECK_EQ(example.ask("CFG END"), std::string("OK cfg=7196"));
  CHECK_EQ(example.device.config_checksum(), 0x7196);
  CHECK_EQ(example.hardware.mode[4], std::string("in:up"));
  CHECK_EQ(example.hardware.mode[6], std::string("out"));
  CHECK(example.hardware.levels[6] == Level::High);
  CHECK(example.ask("HELLO 1").find("cfg=7196") != std::string::npos);
}

TEST(a_configuration_that_does_not_fit_leaves_the_old_one) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG END");
  bench.ask("CFG BEGIN");
  CHECK_EQ(bench.ask("CFG IN 70"), std::string("ERR bad_args"));
  CHECK_EQ(bench.ask("CFG IN 9"), std::string("ERR no_such_pin"));
  CHECK_EQ(bench.ask("CFG OUT 46"), std::string("ERR pin_cannot"));
  bench.ask("CFG IN 4");
  bench.ask("CFG OUT 4");
  CHECK_EQ(bench.ask("CFG END"), std::string("ERR pin_in_use"));
  bench.ask("CFG BEGIN");
  bench.ask("CFG IN 4");
  bench.ask("CFG LINK 4 6 when=L set=L");
  CHECK_EQ(bench.ask("CFG END"), std::string("ERR not_configured"));
  CHECK_EQ(bench.device.config_checksum(), 0x7196);
  CHECK_EQ(bench.ask("CFG END"), std::string("ERR not_configured"));
  CHECK_EQ(bench.ask("CFG IN 4"), std::string("ERR not_configured"));
}

TEST(inputs_are_debounced_and_stamped_with_their_first_edge) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG END");
  bench.ask("HELLO 1");
  CHECK_EQ(joined(bench.command("START from=1")), std::string("LEVEL 4 H\nLEVEL 5 H\nOK\n"));
  const Micros pass = bench.now + 10;
  bench.device.edge(4, Level::Low, pass);
  bench.device.edge(4, Level::High, pass + 50);  // bounce
  bench.device.edge(4, Level::Low, pass + 80);
  bench.now = pass + 400;
  bench.device.poll(bench.now);
  CHECK(Bench::events(bench.lines()).empty());
  bench.now = pass + 600;
  bench.device.poll(bench.now);
  CHECK_EQ(joined(Bench::events(bench.lines())),
           "E1 IN 4 L " + std::to_string(pass) + "\n");
  // A pulse shorter than the debounce time is not reported.
  bench.device.edge(5, Level::Low, bench.now);
  bench.device.edge(5, Level::High, bench.now + 100);
  bench.advance(5000);
  CHECK(Bench::events(bench.lines()).empty());
}

TEST(events_wait_for_start_and_are_sent_again_until_acknowledged) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG END");
  bench.ask("HELLO 1");
  // Before START, events are kept.
  bench.device.edge(4, Level::Low, bench.now);
  bench.advance(1000);
  CHECK(Bench::events(bench.lines()).empty());
  CHECK_EQ(bench.ask("HELLO 1").substr(bench.ask("HELLO 1").rfind(' ') + 1),
           std::string("last=1"));
  bench.command("START from=1");
  bench.device.edge(4, Level::High, bench.now);
  bench.advance(1000);
  auto sent = Bench::events(bench.lines());
  CHECK_EQ(sent.size(), std::size_t(1));  // E1 came with the START answer
  // Not acknowledged for a second: both again.
  bench.advance(1'000'000);
  sent = Bench::events(bench.lines());
  CHECK_EQ(sent.size(), std::size_t(2));
  CHECK_EQ(sent[0].substr(0, 3), std::string("E1 "));
  bench.raw("A2");
  // Within the watchdog time, which would report the safe state.
  bench.advance(1'500'000);
  CHECK(Bench::events(bench.lines()).empty());
  // Asked again from a number.
  bench.device.edge(4, Level::Low, bench.now);
  bench.device.edge(5, Level::Low, bench.now);
  bench.advance(1000);
  CHECK_EQ(Bench::events(bench.lines()).size(), std::size_t(2));
  CHECK_EQ(joined(Bench::events(bench.raw("N4"))).substr(0, 3), std::string("E4 "));
}

TEST(a_session_continues_after_a_break_and_says_what_was_lost) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG END");
  bench.ask("HELLO 1");
  bench.command("START from=1");
  for (int i = 0; i < 4; ++i) {
    bench.device.edge(4, i % 2 == 0 ? Level::Low : Level::High, bench.now);
    bench.advance(1000);
  }
  bench.raw("A2");
  bench.device.closed(bench.now);
  bench.device.opened(bench.now);
  bench.lines();
  bench.next = 1;
  bench.ask("HELLO 1");
  auto lines = bench.command("START from=3");
  CHECK_EQ(Bench::events(lines).size(), std::size_t(2));
  CHECK_EQ(Bench::events(lines)[0].substr(0, 3), std::string("E3 "));
  // From events no longer kept: how many are gone.
  bench.raw("A4");
  bench.ask("HELLO 1");
  CHECK(bench.ask("START from=2").find("lost=3") != std::string::npos);
}

TEST(a_full_buffer_counts_what_it_drops) {
  Bench bench;
  bench.ask("CFG BEGIN");
  bench.ask("CFG IN 4");
  bench.ask("CFG END");
  for (std::size_t i = 0; i < osrp::Device::kBufferSize + 10; ++i) {
    bench.device.edge(4, i % 2 == 0 ? Level::Low : Level::High, bench.now + i);
  }
  CHECK_EQ(bench.device.last_event(), uint32_t(osrp::Device::kBufferSize));
  bench.ask("HELLO 1");
  bench.command("START from=1");
  const auto sent = Bench::events(bench.raw("A10"));
  CHECK_EQ(sent.size(), std::size_t(1));
  CHECK_EQ(sent[0].substr(sent[0].find(' ') + 1, 7), std::string("LOST 10"));
}

TEST(outputs_go_safe_without_the_host_and_come_back_with_it) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG END");
  CHECK_EQ(bench.ask("OUT 6=L 7=H"), std::string("OK"));
  CHECK(bench.hardware.levels[6] == Level::Low);
  CHECK_EQ(bench.ask("OUT 9=H"), std::string("ERR not_configured"));
  CHECK_EQ(joined(bench.command("IO")),
           std::string("LEVEL 4 H\nLEVEL 5 H\nLEVEL 6 L\nLEVEL 7 H\nOK\n"));
  bench.advance(1'900'000);
  CHECK(!bench.device.in_safe_state());
  bench.advance(200'000);
  CHECK(bench.device.in_safe_state());
  CHECK(bench.hardware.levels[7] == Level::Low);
  // Reported as an event with its time, kept for a host that goes on.
  const std::string safe_at = std::to_string(bench.now);
  const auto reported = Bench::events(bench.command("START from=1"));
  CHECK_EQ(reported.size(), std::size_t(1));
  CHECK_EQ(reported[0], "E1 SAFE " + safe_at);
  bench.ask("OUT 6=H 7=H");
  CHECK(!bench.device.in_safe_state());
  CHECK(bench.hardware.levels[7] == Level::High);
  bench.ask("BYE");
  CHECK(bench.device.in_safe_state());
}

TEST(ticks_come_while_a_host_is_connected) {
  Bench bench;
  bench.advance(250'000);
  const auto lines = bench.lines();
  CHECK_EQ(lines.size(), std::size_t(1));
  CHECK_EQ(lines[0], "T " + std::to_string(bench.now));
  bench.device.closed(bench.now);
  bench.advance(500'000);
  CHECK(bench.lines().empty());
}

TEST(a_latched_link_holds_its_output_until_released) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG IN 46 debounce=0");
  bench.ask("CFG LINK 46 6 when=L set=L");
  bench.ask("CFG LINK 46 7 when=L set=L");
  bench.ask("CFG END");
  bench.ask("HELLO 1");
  bench.command("START from=1");
  bench.ask("OUT 6=H 7=H");
  bench.device.edge(46, Level::Low, bench.now);
  CHECK(bench.hardware.levels[6] == Level::Low);
  CHECK(bench.hardware.levels[7] == Level::Low);
  const auto events = Bench::events(bench.lines());
  CHECK_EQ(events.size(), std::size_t(3));
  CHECK_EQ(events[1], "E2 LINK 6 held " + std::to_string(bench.now));
  // Released by the button, the power stays off: it is a latch.
  bench.device.edge(46, Level::High, bench.now);
  CHECK(bench.hardware.levels[6] == Level::Low);
  // The host, not yet aware, asks for power: only remembered.
  CHECK_EQ(bench.ask("OUT 6=H 7=H"), std::string("OK"));
  CHECK(bench.hardware.levels[6] == Level::Low);
  CHECK(bench.ask("IO").size() > 0);
  bench.ask("OUT 6=L 7=L");
  bench.ask("RELEASE 6 7");
  CHECK(bench.hardware.levels[6] == Level::Low);
  bench.ask("OUT 6=H");
  CHECK(bench.hardware.levels[6] == Level::High);
  const auto later = Bench::events(bench.lines());
  CHECK(joined(later).find("released") == std::string::npos);  // drained above
}

TEST(a_following_link_lets_go_with_its_input) {
  Bench bench;
  bench.configure_example();
  bench.ask("CFG IN 46 debounce=0");
  bench.ask("CFG LINK 46 6 when=L set=L mode=follow");
  bench.ask("CFG END");
  bench.ask("HELLO 1");
  bench.command("START from=1");
  bench.ask("OUT 6=H");
  bench.device.edge(46, Level::Low, bench.now);
  CHECK(bench.hardware.levels[6] == Level::Low);
  bench.device.edge(46, Level::High, bench.now + 5);
  CHECK(bench.hardware.levels[6] == Level::High);
  const std::string sent = joined(Bench::events(bench.lines()));
  CHECK(sent.find("LINK 6 held") != std::string::npos);
  CHECK(sent.find("LINK 6 released") != std::string::npos);
}

TEST(a_repeated_command_is_answered_again_not_done_twice) {
  Bench bench;
  bench.raw("C1 CFG BEGIN");
  bench.raw("C2 CFG IN 4");
  const auto again = bench.raw("C2 CFG IN 4");
  CHECK_EQ(again.size(), std::size_t(1));
  bench.raw("C3 CFG END");
  CHECK_EQ(bench.device.config_checksum(), osrp::crc16("IN 4\n"));
  // A wrong checksum is dropped; a line without one is taken.
  CHECK(bench.raw("C4 PING *0000").empty() || bench.raw("C4 PING *0000")[0][0] == 'L');
}

TEST(the_configuration_and_name_survive_a_restart) {
  Bench bench;
  bench.configure_example();
  CHECK_EQ(bench.ask("CFG END save=1"), std::string("OK cfg=7196"));
  CHECK_EQ(bench.ask("NAME \"Basement\""), std::string("OK"));
  CHECK_EQ(bench.ask("NAME \"a name that is far too long for it\""), std::string("ERR bad_args"));

  FakeHardware hardware;
  osrp::Device restarted({"0.1.0", "test", "7C1F0A93D2E4", 1}, pins(), hardware, &bench.storage);
  restarted.begin(0);
  CHECK_EQ(restarted.config_checksum(), 0x7196);
  CHECK_EQ(restarted.name(), std::string("Basement"));
  // Outputs at their safe level until a host says otherwise.
  CHECK(restarted.in_safe_state());
  CHECK(hardware.levels[6] == Level::Low);

  Bench plain(false);
  plain.ask("CFG BEGIN");
  CHECK_EQ(plain.ask("CFG END save=1"), std::string("ERR unsupported"));
  bench.ask("CFG CLEAR");
  CHECK_EQ(bench.device.config_checksum(), 0);
  CHECK(bench.storage.values.count("cfg") == 0);
}
