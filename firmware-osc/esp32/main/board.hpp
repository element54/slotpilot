// SPDX-License-Identifier: GPL-3.0-or-later
//
// The ESP32-C3's pins for OSRP and what the device says about itself.

#pragma once

#include <vector>

#include "osrp/device.hpp"

namespace osc {

/// The pins a track may use, numbered by GPIO. Left out: GPIO 0 (OSRP has
/// no pin 0), 2 and 8 (strapping pins, often an LED on 8), 9 (the BOOT
/// button, which resets the Wi-Fi settings), 11 (flash supply), 12–17
/// (flash), 18 and 19 (USB).
std::vector<osrp::PinInfo> track_pins();

/// Firmware version, board, uid (the factory MAC address in hex) and a
/// random boot number.
osrp::Identity identity();

/// Pins through the GPIO driver; input edges go to `channels.edges` with
/// their time, taken in the interrupt.
class GpioHardware : public osrp::Hardware {
 public:
  GpioHardware();
  void make_input(uint8_t pin, osrp::Pull pull) override;
  void make_output(uint8_t pin, osrp::Level level) override;
  void release(uint8_t pin) override;
  void write(uint8_t pin, osrp::Level level) override;
  osrp::Level read(uint8_t pin) override;
};

}  // namespace osc
