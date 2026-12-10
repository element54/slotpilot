// SPDX-License-Identifier: GPL-3.0-or-later

#include "wifi.hpp"

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstring>
#include <mutex>

#include "driver/gpio.h"
#include "esp_event.h"
#include "esp_http_server.h"
#include "esp_log.h"
#include "esp_netif.h"
#include "esp_system.h"
#include "esp_timer.h"
#include "esp_wifi.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "mdns.h"
#include "storage.hpp"

namespace osc {

namespace {

constexpr const char* kTag = "osc-wifi";
constexpr int64_t kJoinTimeout = 20'000'000;
constexpr gpio_num_t kBootButton = GPIO_NUM_9;
constexpr uint16_t kOsrpPort = 7350;

NvsStorage settings("wifi");
osrp::Identity me;
std::string ssid;
std::string password;
std::string device_name;
std::mutex name_lock;

esp_timer_handle_t join_timer;
httpd_handle_t setup_server;
std::atomic<bool> access_point{false};
std::atomic<bool> announced{false};

std::string lower(std::string text) {
  std::transform(text.begin(), text.end(), text.begin(),
                 [](unsigned char c) { return static_cast<char>(std::tolower(c)); });
  return text;
}

std::string instance_name(const std::string& name) {
  return name.empty() ? "OSRP " + me.uid : name;
}

// --- mDNS ------------------------------------------------------------------

void announce() {
  if (announced.exchange(true)) return;
  std::string name;
  {
    std::lock_guard<std::mutex> guard(name_lock);
    name = device_name;
  }
  mdns_init();
  mdns_hostname_set(("osrp-" + lower(me.uid)).c_str());
  const std::string instance = instance_name(name);
  mdns_instance_name_set(instance.c_str());
  mdns_txt_item_t txt[] = {
      {"proto", osrp::Device::kProto},
      {"uid", me.uid.c_str()},
      {"board", me.board.c_str()},
      {"fw", me.firmware.c_str()},
      {"name", name.c_str()},
  };
  const std::size_t count = name.empty() ? 4 : 5;
  mdns_service_add(instance.c_str(), "_osrp", "_tcp", kOsrpPort, txt, count);
}

// --- The setup page --------------------------------------------------------

std::string escape(const std::string& text) {
  std::string out;
  for (char c : text) {
    switch (c) {
      case '&': out += "&amp;"; break;
      case '<': out += "&lt;"; break;
      case '>': out += "&gt;"; break;
      case '"': out += "&quot;"; break;
      default: out += c;
    }
  }
  return out;
}

std::string page(const std::string& body) {
  return "<!DOCTYPE html><html><head><meta charset=\"utf-8\">"
         "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">"
         "<title>OSC setup</title><style>body{font-family:sans-serif;max-width:28em;"
         "margin:2em auto;padding:0 1em}label{display:block;margin:1em 0 .3em}"
         "input{width:100%;padding:.5em;box-sizing:border-box}button{margin-top:1.5em;"
         "padding:.6em 1.2em}small{color:#666}</style></head><body><h1>OSC</h1>" +
         body + "<p><small>uid " + me.uid + " &middot; " + escape(me.board) + " &middot; " +
         escape(me.firmware) + "</small></p></body></html>";
}

esp_err_t show_form(httpd_req_t* request) {
  const std::string html = page(
      "<p>Choose the Wi-Fi network this track controller joins.</p>"
      "<form method=\"post\" action=\"/\"><label for=\"s\">Network (SSID)</label>"
      "<input id=\"s\" name=\"ssid\" maxlength=\"32\" required value=\"" +
      escape(ssid) +
      "\"><label for=\"p\">Password</label>"
      "<input id=\"p\" name=\"password\" type=\"password\" maxlength=\"63\">"
      "<button type=\"submit\">Save and connect</button></form>");
  httpd_resp_set_type(request, "text/html");
  return httpd_resp_send(request, html.c_str(), static_cast<ssize_t>(html.size()));
}

int hex_digit(char c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

/// The value of `key` in an `application/x-www-form-urlencoded` body.
std::string form_value(const std::string& body, const std::string& key) {
  std::size_t start = 0;
  while (start <= body.size()) {
    std::size_t end = body.find('&', start);
    if (end == std::string::npos) end = body.size();
    const std::string pair = body.substr(start, end - start);
    const std::size_t eq = pair.find('=');
    if (eq != std::string::npos && pair.substr(0, eq) == key) {
      std::string value;
      for (std::size_t i = eq + 1; i < pair.size(); ++i) {
        if (pair[i] == '+') {
          value += ' ';
        } else if (pair[i] == '%' && i + 2 < pair.size() && hex_digit(pair[i + 1]) >= 0 &&
                   hex_digit(pair[i + 2]) >= 0) {
          value += static_cast<char>(hex_digit(pair[i + 1]) * 16 + hex_digit(pair[i + 2]));
          i += 2;
        } else {
          value += pair[i];
        }
      }
      return value;
    }
    start = end + 1;
  }
  return {};
}

void restart(void*) {
  esp_restart();
}

esp_err_t save_form(httpd_req_t* request) {
  std::string body;
  char buffer[128];
  while (body.size() < 512) {
    const int n = httpd_req_recv(request, buffer, sizeof buffer);
    if (n == HTTPD_SOCK_ERR_TIMEOUT) continue;
    if (n <= 0) break;
    body.append(buffer, static_cast<std::size_t>(n));
  }
  const std::string new_ssid = form_value(body, "ssid");
  const std::string new_password = form_value(body, "password");
  if (new_ssid.empty() || new_ssid.size() > 32 || new_password.size() > 63) {
    httpd_resp_send_err(request, HTTPD_400_BAD_REQUEST, "SSID or password not valid");
    return ESP_FAIL;
  }
  settings.save("ssid", new_ssid);
  settings.save("password", new_password);
  const std::string html = page("<p>Saved. The controller restarts and joins <b>" +
                                escape(new_ssid) +
                                "</b>. If it cannot, this network comes back in a minute.</p>");
  httpd_resp_set_type(request, "text/html");
  httpd_resp_send(request, html.c_str(), static_cast<ssize_t>(html.size()));
  // After the answer has gone out.
  esp_timer_create_args_t args = {};
  args.callback = restart;
  args.name = "osc-restart";
  esp_timer_handle_t timer;
  esp_timer_create(&args, &timer);
  esp_timer_start_once(timer, 1'500'000);
  return ESP_OK;
}

void start_setup_page() {
  if (setup_server != nullptr) return;
  httpd_config_t config = HTTPD_DEFAULT_CONFIG();
  if (httpd_start(&setup_server, &config) != ESP_OK) return;
  httpd_uri_t form = {};
  form.uri = "/";
  form.method = HTTP_GET;
  form.handler = show_form;
  httpd_register_uri_handler(setup_server, &form);
  httpd_uri_t save = {};
  save.uri = "/";
  save.method = HTTP_POST;
  save.handler = save_form;
  httpd_register_uri_handler(setup_server, &save);
}

void stop_setup_page() {
  if (setup_server == nullptr) return;
  httpd_stop(setup_server);
  setup_server = nullptr;
}

// --- Station and access point ---------------------------------------------

void open_access_point() {
  if (access_point.exchange(true)) return;
  const std::string name = "OSC-" + me.uid.substr(me.uid.size() - 4);
  wifi_config_t config = {};
  std::memcpy(config.ap.ssid, name.data(), name.size());
  config.ap.ssid_len = static_cast<uint8_t>(name.size());
  config.ap.channel = 1;
  config.ap.authmode = WIFI_AUTH_OPEN;
  config.ap.max_connection = 2;
  esp_wifi_set_mode(ssid.empty() ? WIFI_MODE_AP : WIFI_MODE_APSTA);
  esp_wifi_set_config(WIFI_IF_AP, &config);
  start_setup_page();
  ESP_LOGW(kTag, "setup access point %s open", name.c_str());
}

void close_access_point() {
  if (!access_point.exchange(false)) return;
  stop_setup_page();
  esp_wifi_set_mode(WIFI_MODE_STA);
}

void join_timed_out(void*) {
  open_access_point();
}

void on_event(void*, esp_event_base_t base, int32_t id, void* data) {
  if (base == WIFI_EVENT && id == WIFI_EVENT_STA_START) {
    esp_wifi_connect();
  } else if (base == WIFI_EVENT && id == WIFI_EVENT_STA_DISCONNECTED) {
    if (!esp_timer_is_active(join_timer)) esp_timer_start_once(join_timer, kJoinTimeout);
    esp_wifi_connect();
  } else if (base == IP_EVENT && id == IP_EVENT_STA_GOT_IP) {
    auto* got = static_cast<ip_event_got_ip_t*>(data);
    ESP_LOGW(kTag, "joined %s as " IPSTR, ssid.c_str(), IP2STR(&got->ip_info.ip));
    esp_timer_stop(join_timer);
    close_access_point();
    announce();
  }
}

void button_task(void*) {
  gpio_config_t config = {};
  config.pin_bit_mask = 1ULL << kBootButton;
  config.mode = GPIO_MODE_INPUT;
  config.pull_up_en = GPIO_PULLUP_ENABLE;
  gpio_config(&config);
  int held = 0;
  for (;;) {
    vTaskDelay(pdMS_TO_TICKS(100));
    held = gpio_get_level(kBootButton) == 0 ? held + 1 : 0;
    if (held == 50) {
      ESP_LOGW(kTag, "BOOT held: Wi-Fi settings forgotten");
      settings.erase("ssid");
      settings.erase("password");
      vTaskDelay(pdMS_TO_TICKS(200));
      esp_restart();
    }
  }
}

}  // namespace

void start_wifi(const osrp::Identity& identity, const std::string& name) {
  me = identity;
  device_name = name;
  settings.load("ssid", ssid);
  settings.load("password", password);

  esp_netif_init();
  esp_event_loop_create_default();
  esp_netif_t* station = esp_netif_create_default_wifi_sta();
  esp_netif_create_default_wifi_ap();
  esp_netif_set_hostname(station, ("osrp-" + lower(me.uid)).c_str());
  wifi_init_config_t init = WIFI_INIT_CONFIG_DEFAULT();
  esp_wifi_init(&init);
  esp_wifi_set_storage(WIFI_STORAGE_RAM);
  esp_event_handler_register(WIFI_EVENT, ESP_EVENT_ANY_ID, on_event, nullptr);
  esp_event_handler_register(IP_EVENT, IP_EVENT_STA_GOT_IP, on_event, nullptr);
  esp_timer_create_args_t timer = {};
  timer.callback = join_timed_out;
  timer.name = "osc-join";
  esp_timer_create(&timer, &join_timer);

  if (ssid.empty()) {
    esp_wifi_set_mode(WIFI_MODE_AP);
    esp_wifi_start();
    open_access_point();
  } else {
    wifi_config_t config = {};
    std::memcpy(config.sta.ssid, ssid.data(), std::min(ssid.size(), sizeof config.sta.ssid));
    std::memcpy(config.sta.password, password.data(),
                std::min(password.size(), sizeof config.sta.password - 1));
    esp_wifi_set_mode(WIFI_MODE_STA);
    esp_wifi_set_config(WIFI_IF_STA, &config);
    esp_wifi_start();
    esp_timer_start_once(join_timer, kJoinTimeout);
  }
  // Passes must not wait for the radio to wake up.
  esp_wifi_set_ps(WIFI_PS_NONE);
  xTaskCreate(button_task, "osc-button", 2560, nullptr, 2, nullptr);
}

void announce_name(const std::string& name) {
  {
    std::lock_guard<std::mutex> guard(name_lock);
    device_name = name;
  }
  if (!announced) return;
  const std::string instance = instance_name(name);
  mdns_instance_name_set(instance.c_str());
  mdns_service_instance_name_set("_osrp", "_tcp", instance.c_str());
  if (name.empty()) {
    mdns_service_txt_item_remove("_osrp", "_tcp", "name");
  } else {
    mdns_service_txt_item_set("_osrp", "_tcp", "name", name.c_str());
  }
}

}  // namespace osc
