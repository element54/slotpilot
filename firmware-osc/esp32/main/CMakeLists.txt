# SPDX-License-Identifier: GPL-3.0-or-later
idf_component_register(
  SRCS main.cpp board.cpp storage.cpp usb_link.cpp tcp_link.cpp wifi.cpp
  INCLUDE_DIRS .
  REQUIRES osrp esp_driver_gpio esp_driver_usb_serial_jtag esp_timer esp_wifi
           esp_netif esp_event nvs_flash esp_http_server esp_app_format log)
