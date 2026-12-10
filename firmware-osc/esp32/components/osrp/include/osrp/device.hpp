// SPDX-License-Identifier: GPL-3.0-or-later
//
// The device's side of an OSRP session (capabilities `io` and `persist`),
// without any hardware: the firmware hands it the lines the host sends,
// the input edges it sees and the time, and sends what it gives back. The
// hardware is reached through `Hardware` and `Storage`, so the same code
// runs on the board and in the tests on the host.

#pragma once

#include <cstdint>
#include <deque>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "osrp/line.hpp"

namespace osrp {

enum class Level : uint8_t { Low, High };
enum class Pull : uint8_t { None, Up, Down };

/// A pin the device offers; `id` is 1 to 64 (on an ESP32 the GPIO number).
struct PinInfo {
  uint8_t id;
  std::string label;
  bool in;
  bool out;
  bool pullup;
  bool pulldown;
};

/// What the device does with its pins.
class Hardware {
 public:
  virtual ~Hardware() = default;
  virtual void make_input(uint8_t pin, Pull pull) = 0;
  /// Makes `pin` an output at `level`.
  virtual void make_output(uint8_t pin, Level level) = 0;
  /// Leaves `pin` floating, as an input without pull.
  virtual void release(uint8_t pin) = 0;
  virtual void write(uint8_t pin, Level level) = 0;
  virtual Level read(uint8_t pin) = 0;
};

/// Where the device keeps what survives a restart (capability `persist`).
class Storage {
 public:
  virtual ~Storage() = default;
  virtual bool save(std::string_view key, std::string_view value) = 0;
  /// `false` if nothing is stored under `key`.
  virtual bool load(std::string_view key, std::string& value) = 0;
  virtual bool erase(std::string_view key) = 0;
};

struct Identity {
  std::string firmware;
  std::string board;
  /// Fixed, upper-case hex, e.g. from the chip's MAC address.
  std::string uid;
  /// Random for every start of the device.
  uint32_t boot;
};

/// Times in microseconds of the device clock since it started.
using Micros = uint64_t;

class Device {
 public:
  /// The protocol version the device speaks.
  static constexpr const char* kProto = "1.0";
  /// Events kept until the host acknowledges them.
  static constexpr std::size_t kBufferSize = 512;
  static constexpr Micros kTickEvery = 200'000;
  static constexpr Micros kResendAfter = 1'000'000;
  static constexpr uint32_t kDefaultWatchdogMs = 2000;
  static constexpr std::size_t kMaxName = 32;

  /// `storage` may be null: then the device has no capability `persist`.
  Device(Identity identity, std::vector<PinInfo> pins, Hardware& hardware, Storage* storage);

  /// At power-up: takes the stored name and configuration, the outputs at
  /// their safe level until a host connects.
  void begin(Micros now);
  /// A host connected (e.g. over TCP) or went away: a session ends with
  /// the connection, but the buffer and configuration stay.
  void opened(Micros now);
  void closed(Micros now);

  /// A line from the host, without its line end.
  void receive(std::string_view text, Micros now);
  /// An input pin changed to `level` at `at` (not debounced yet).
  void edge(uint8_t pin, Level level, Micros at);
  /// Debounces, ticks, sends events again and watches the host; call often.
  void poll(Micros now);

  /// A log line (`L level "text"`) for the host while one is connected,
  /// e.g. what the firmware around the core wants to say.
  void log(const char* level, const std::string& text);

  /// What to send to the host, lines with their line ends.
  std::string take_output();

  /// The pins configured as inputs, whose edges the firmware must report.
  std::vector<uint8_t> input_pins() const;
  /// The checksum of the configuration in force, 0 for none.
  uint16_t config_checksum() const { return config_.checksum; }
  const std::string& name() const { return name_; }
  bool in_safe_state() const { return safe_; }
  /// The last event sequence number given.
  uint32_t last_event() const { return last_seq_; }

 private:
  struct Input {
    uint8_t pin;
    Pull pull;
    uint32_t debounce_us;
    Level reported;
    Level raw;
    bool pending;
    /// A change went back within the debounce time; if it comes again in
    /// time, it began at `first_edge`.
    bool bounced;
    Micros first_edge;
    Micros last_edge;
  };
  struct Output {
    uint8_t pin;
    Level init;
    Level safe;
    /// The level last asked for by `OUT`, else `init`.
    Level wanted;
    bool held;
    Level held_level;
    /// The link holding it, an index into `links`.
    std::size_t holder;
  };
  struct Link {
    uint8_t input;
    uint8_t output;
    Level when;
    Level set;
    bool latch;
  };
  struct Config {
    std::vector<Input> inputs;
    std::vector<Output> outputs;
    std::vector<Link> links;
    uint32_t watchdog_ms = kDefaultWatchdogMs;
    /// The configuration lines, words after `CFG`, each ending in `\n`.
    std::string text;
    uint16_t checksum = 0;
  };
  struct Event {
    uint32_t seq;
    std::string text;
  };
  struct Answer {
    std::vector<std::vector<std::string>> data;
    std::vector<std::string> final;
  };

  Answer command(const std::vector<std::string>& words, Micros now);
  Answer hello(const std::vector<std::string>& words);
  Answer configure(const std::vector<std::string>& words, Micros now);
  Answer start(const std::vector<std::string>& words, Micros now);
  Answer out(const std::vector<std::string>& words, Micros now);
  Answer release_outputs(const std::vector<std::string>& words, Micros now);
  Answer io() const;
  Answer set_name(const std::vector<std::string>& words);

  /// Adds the line `words` (after `CFG`) to `config`; an error code if it
  /// does not fit.
  const char* add_line(Config& config, const std::vector<std::string>& words) const;
  /// Checks `config` as a whole; an error code if it does not fit.
  const char* check(const Config& config) const;
  void apply(Config config, bool safe, Micros now);

  const PinInfo* pin(uint8_t id) const;
  Input* input(uint8_t pin);
  Output* output(uint8_t pin);
  const Output* output(uint8_t pin) const;
  Level level_of(const Output& output) const;
  void drive(Output& output);
  void commit(Input& input, Micros now);
  void hold(std::size_t link, Micros now);
  void unhold(Output& output, Micros now);
  void enter_safe_state();

  void push_event(std::string text, Micros now);
  void send_events(Micros now);
  void acknowledge(uint32_t seq, Micros now);
  void send(Kind kind, uint32_t number, std::vector<std::string> fields);

  Identity identity_;
  std::vector<PinInfo> pins_;
  Hardware& hardware_;
  Storage* storage_;
  std::string name_;

  Config config_;
  std::optional<Config> collecting_;
  bool safe_ = false;

  bool open_ = false;
  bool session_ = false;
  Micros last_host_line_ = 0;
  Micros last_tick_ = 0;

  std::deque<Event> buffer_;
  uint32_t last_seq_ = 0;
  uint32_t acked_ = 0;
  uint32_t sent_upto_ = 0;
  uint32_t lost_ = 0;
  Micros ack_wait_since_ = 0;

  /// The last command answered, to answer a repetition again.
  uint32_t last_command_ = 0;
  std::vector<std::string> last_answer_;

  std::string output_;
};

/// The checksum of a configuration as the specification defines it.
uint16_t config_checksum(std::string_view text);

}  // namespace osrp
