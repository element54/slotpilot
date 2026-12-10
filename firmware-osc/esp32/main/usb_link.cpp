// SPDX-License-Identifier: GPL-3.0-or-later

#include "driver/usb_serial_jtag.h"
#include "links.hpp"
#include "messages.hpp"

namespace osc {

namespace {

void usb_task(void*) {
  LineSplitter lines(Source::Usb);
  char buffer[128];
  for (;;) {
    const int n = usb_serial_jtag_read_bytes(buffer, sizeof buffer, pdMS_TO_TICKS(100));
    if (n > 0) lines.feed(buffer, static_cast<std::size_t>(n));
  }
}

}  // namespace

void start_usb() {
  usb_serial_jtag_driver_config_t config = USB_SERIAL_JTAG_DRIVER_CONFIG_DEFAULT();
  config.tx_buffer_size = 4096;
  config.rx_buffer_size = 1024;
  usb_serial_jtag_driver_install(&config);
  xTaskCreate(usb_task, "osc-usb", 3072, nullptr, 6, nullptr);
}

bool usb_connected() {
  return usb_serial_jtag_is_connected();
}

void usb_send(std::string_view text) {
  // Without a host reading, the buffer fills; what does not fit is lost,
  // and the host asks for events again.
  usb_serial_jtag_write_bytes(text.data(), text.size(), pdMS_TO_TICKS(20));
}

}  // namespace osc
