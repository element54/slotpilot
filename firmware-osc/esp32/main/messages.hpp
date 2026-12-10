// SPDX-License-Identifier: GPL-3.0-or-later
//
// What the tasks around the OSRP core hand it. One task, the core task in
// main.cpp, owns the osrp::Device; everything else reaches it through two
// queues and wakes it with a task notification:
//
// - input edges, from the GPIO interrupt (small items, many of them);
// - lines and connection changes, from USB and TCP, and log messages.

#pragma once

#include <cstddef>
#include <cstdint>
#include <string_view>

#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "freertos/task.h"
#include "osrp/line.hpp"

namespace osc {

/// Where a host talks to the device.
enum class Source : uint8_t { None, Usb, Tcp };

struct EdgeMessage {
  int64_t at;  // esp_timer time, µs since boot
  uint8_t pin;
  uint8_t level;  // 0 or 1
};

struct HostMessage {
  enum class Kind : uint8_t { Line, Opened, Closed, Log };
  Kind kind;
  Source source;
  /// For `Log`: 'E', 'W', 'I' or 'D'.
  char level;
  uint16_t length;
  char text[osrp::kMaxLine + 1];
};

/// The queues and the task they wake; set up by main.cpp before any task
/// starts.
struct Channels {
  QueueHandle_t edges;
  QueueHandle_t hosts;
  TaskHandle_t core;
};
extern Channels channels;

/// Hands the core a line, a connection change or a log message; drops it
/// if the core is too far behind. Not from an interrupt.
void post(HostMessage::Kind kind, Source source, std::string_view text = {}, char level = 0);

/// Collects bytes into lines and posts each complete one.
class LineSplitter {
 public:
  explicit LineSplitter(Source source) : source_(source) {}
  void feed(const char* data, std::size_t size);
  void clear() {
    length_ = 0;
    overlong_ = false;
  }

 private:
  Source source_;
  char line_[osrp::kMaxLine + 2];
  std::size_t length_ = 0;
  bool overlong_ = false;
};

}  // namespace osc
