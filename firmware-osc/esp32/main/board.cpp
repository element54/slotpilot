// SPDX-License-Identifier: GPL-3.0-or-later

#include "board.hpp"

#include <cstdio>

#include "driver/gpio.h"
#include "esp_app_desc.h"
#include "esp_mac.h"
#include "esp_random.h"
#include "esp_timer.h"
#include "messages.hpp"
#include "sdkconfig.h"

namespace osc {

namespace {

void edge_isr(void* arg) {
  const auto pin = static_cast<uint8_t>(reinterpret_cast<uintptr_t>(arg));
  const EdgeMessage edge{esp_timer_get_time(), pin,
                         static_cast<uint8_t>(gpio_get_level(static_cast<gpio_num_t>(pin)))};
  BaseType_t woken = pdFALSE;
  xQueueSendFromISR(channels.edges, &edge, &woken);
  vTaskNotifyGiveFromISR(channels.core, &woken);
  portYIELD_FROM_ISR(woken);
}

}  // namespace

std::vector<osrp::PinInfo> track_pins() {
  std::vector<osrp::PinInfo> pins;
  for (uint8_t id : {1, 3, 4, 5, 6, 7, 10, 20, 21}) {
    pins.push_back({id, "GPIO" + std::to_string(id), true, true, true, true});
  }
  return pins;
}

osrp::Identity identity() {
  uint8_t mac[6] = {};
  esp_efuse_mac_get_default(mac);
  char uid[13];
  std::snprintf(uid, sizeof uid, "%02X%02X%02X%02X%02X%02X", mac[0], mac[1], mac[2], mac[3],
                mac[4], mac[5]);
  return {esp_app_get_description()->version, CONFIG_IDF_TARGET, uid, esp_random()};
}

GpioHardware::GpioHardware() {
  gpio_install_isr_service(0);
}

void GpioHardware::make_input(uint8_t pin, osrp::Pull pull) {
  const auto gpio = static_cast<gpio_num_t>(pin);
  gpio_config_t config = {};
  config.pin_bit_mask = 1ULL << pin;
  config.mode = GPIO_MODE_INPUT;
  config.pull_up_en = pull == osrp::Pull::Up ? GPIO_PULLUP_ENABLE : GPIO_PULLUP_DISABLE;
  config.pull_down_en = pull == osrp::Pull::Down ? GPIO_PULLDOWN_ENABLE : GPIO_PULLDOWN_DISABLE;
  config.intr_type = GPIO_INTR_ANYEDGE;
  gpio_config(&config);
  gpio_isr_handler_add(gpio, edge_isr, reinterpret_cast<void*>(static_cast<uintptr_t>(pin)));
}

void GpioHardware::make_output(uint8_t pin, osrp::Level level) {
  const auto gpio = static_cast<gpio_num_t>(pin);
  // The level first, so the pin never shows the other one.
  gpio_set_level(gpio, level == osrp::Level::High ? 1 : 0);
  gpio_config_t config = {};
  config.pin_bit_mask = 1ULL << pin;
  config.mode = GPIO_MODE_OUTPUT;
  config.intr_type = GPIO_INTR_DISABLE;
  gpio_config(&config);
}

void GpioHardware::release(uint8_t pin) {
  const auto gpio = static_cast<gpio_num_t>(pin);
  gpio_isr_handler_remove(gpio);
  gpio_reset_pin(gpio);
}

void GpioHardware::write(uint8_t pin, osrp::Level level) {
  gpio_set_level(static_cast<gpio_num_t>(pin), level == osrp::Level::High ? 1 : 0);
}

osrp::Level GpioHardware::read(uint8_t pin) {
  return gpio_get_level(static_cast<gpio_num_t>(pin)) != 0 ? osrp::Level::High : osrp::Level::Low;
}

}  // namespace osc
