// SPDX-License-Identifier: GPL-3.0-or-later
//
// OSC on the ESP32-C3: the OSRP core in one task, fed by the GPIO
// interrupt, USB Serial/JTAG and TCP (see messages.hpp).

#include <cstdarg>
#include <cstdio>
#include <algorithm>
#include <cstring>
#include <string>

#include "board.hpp"
#include "esp_log.h"
#include "esp_timer.h"
#include "links.hpp"
#include "messages.hpp"
#include "osrp/device.hpp"
#include "storage.hpp"
#include "wifi.hpp"

namespace osc {

Channels channels;

void post(HostMessage::Kind kind, Source source, std::string_view text, char level) {
  HostMessage message;
  message.kind = kind;
  message.source = source;
  message.level = level;
  message.length = static_cast<uint16_t>(std::min(text.size(), osrp::kMaxLine));
  std::memcpy(message.text, text.data(), message.length);
  if (xQueueSend(channels.hosts, &message, 0) == pdTRUE) xTaskNotifyGive(channels.core);
}

void LineSplitter::feed(const char* data, std::size_t size) {
  for (std::size_t i = 0; i < size; ++i) {
    const char c = data[i];
    if (c == '\n') {
      if (!overlong_) post(HostMessage::Kind::Line, source_, std::string_view(line_, length_));
      length_ = 0;
      overlong_ = false;
    } else if (length_ < sizeof line_) {
      line_[length_++] = c;
    } else {
      // Longer than any line may be: dropped whole.
      overlong_ = true;
    }
  }
}

namespace {

constexpr const char* kTag = "osc";

const char* level_name(char level) {
  switch (level) {
    case 'E': return "error";
    case 'W': return "warn";
    case 'I': return "info";
    default: return "debug";
  }
}

/// ESP-IDF's log messages ("W (1234) tag: text") become OSRP log lines.
int forward_log(const char* format, va_list args) {
  char text[osrp::kMaxLine];
  int n = std::vsnprintf(text, sizeof text, format, args);
  if (n <= 0) return n;
  std::string_view line(text, std::min<std::size_t>(static_cast<std::size_t>(n), sizeof text - 1));
  while (!line.empty() && (line.back() == '\n' || line.back() == '\r')) line.remove_suffix(1);
  const char level = line.empty() ? 'D' : line[0];
  // Without the level and the time.
  const std::size_t close = line.find(") ");
  if (close != std::string_view::npos && close < 16) line.remove_prefix(close + 2);
  if (!line.empty() && channels.hosts != nullptr && channels.core != nullptr) {
    post(HostMessage::Kind::Log, Source::None, line, level);
  }
  return n;
}

bool is_hello(std::string_view line) {
  const std::size_t space = line.find(' ');
  return !line.empty() && line[0] == 'C' && space != std::string_view::npos &&
         line.substr(space + 1, 5) == "HELLO";
}

/// The task that owns the device.
struct Core {
  GpioHardware hardware;
  NvsStorage storage{"osrp"};
  osrp::Device device;
  Source active = Source::None;
  std::string announced_name;

  explicit Core(const osrp::Identity& identity)
      : device(identity, track_pins(), hardware, &storage) {}

  static osrp::Micros now() { return static_cast<osrp::Micros>(esp_timer_get_time()); }

  void switch_to(Source source) {
    if (active == source) return;
    if (active != Source::None) device.closed(now());
    active = source;
    if (active != Source::None) device.opened(now());
  }

  void handle(const HostMessage& message) {
    const std::string_view text(message.text, message.length);
    switch (message.kind) {
      case HostMessage::Kind::Opened:
        // A new TCP connection replaces whatever host was there.
        switch_to(message.source);
        break;
      case HostMessage::Kind::Closed:
        if (active == message.source) switch_to(Source::None);
        break;
      case HostMessage::Kind::Line:
        // A host on the other link takes over with HELLO; anything else
        // from it is noise.
        if (message.source != active) {
          if (!is_hello(text)) break;
          switch_to(message.source);
        }
        device.receive(text, now());
        break;
      case HostMessage::Kind::Log:
        device.log(level_name(message.level), std::string(text));
        break;
    }
  }

  void flush() {
    const std::string output = device.take_output();
    if (output.empty()) return;
    if (active == Source::Usb) usb_send(output);
    if (active == Source::Tcp) tcp_send(output);
  }

  void run() {
    device.begin(now());
    announced_name = device.name();
    start_wifi(identity(), announced_name);
    start_usb();
    start_tcp();
    ESP_LOGW(kTag, "OSC %s ready", device.name().c_str());
    for (;;) {
      ulTaskNotifyTake(pdTRUE, pdMS_TO_TICKS(5));
      EdgeMessage edge;
      while (xQueueReceive(channels.edges, &edge, 0) == pdTRUE) {
        device.edge(edge.pin, edge.level != 0 ? osrp::Level::High : osrp::Level::Low,
                    static_cast<osrp::Micros>(edge.at));
      }
      HostMessage message;
      while (xQueueReceive(channels.hosts, &message, 0) == pdTRUE) {
        handle(message);
        flush();
      }
      if (active == Source::Usb && !usb_connected()) switch_to(Source::None);
      device.poll(now());
      flush();
      if (device.name() != announced_name) {
        announced_name = device.name();
        announce_name(announced_name);
      }
    }
  }
};

void core_task(void*) {
  // Built here, in the task's own stack and on the heap, not at start-up.
  auto* core = new Core(identity());
  core->run();
}

}  // namespace

}  // namespace osc

extern "C" void app_main() {
  using namespace osc;
  init_nvs();
  channels.edges = xQueueCreate(256, sizeof(EdgeMessage));
  channels.hosts = xQueueCreate(24, sizeof(HostMessage));
  esp_log_set_vprintf(forward_log);
  esp_log_level_set("osc", ESP_LOG_INFO);
  esp_log_level_set("osc-wifi", ESP_LOG_INFO);
  esp_log_level_set("osc-tcp", ESP_LOG_INFO);
  // Above Wi-Fi's helpers, below the Wi-Fi driver itself.
  xTaskCreate(core_task, "osc-core", 8192, nullptr, 10, &channels.core);
}
