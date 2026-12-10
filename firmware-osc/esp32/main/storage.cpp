// SPDX-License-Identifier: GPL-3.0-or-later

#include "storage.hpp"

#include "nvs.h"
#include "nvs_flash.h"

namespace osc {

void init_nvs() {
  esp_err_t err = nvs_flash_init();
  if (err == ESP_ERR_NVS_NO_FREE_PAGES || err == ESP_ERR_NVS_NEW_VERSION_FOUND) {
    nvs_flash_erase();
    nvs_flash_init();
  }
}

bool NvsStorage::save(std::string_view key, std::string_view value) {
  nvs_handle_t handle;
  if (nvs_open(space_, NVS_READWRITE, &handle) != ESP_OK) return false;
  const std::string name(key);
  bool ok = nvs_set_blob(handle, name.c_str(), value.data(), value.size()) == ESP_OK &&
            nvs_commit(handle) == ESP_OK;
  nvs_close(handle);
  return ok;
}

bool NvsStorage::load(std::string_view key, std::string& value) {
  nvs_handle_t handle;
  if (nvs_open(space_, NVS_READONLY, &handle) != ESP_OK) return false;
  const std::string name(key);
  std::size_t size = 0;
  bool ok = nvs_get_blob(handle, name.c_str(), nullptr, &size) == ESP_OK;
  if (ok) {
    value.assign(size, '\0');
    ok = nvs_get_blob(handle, name.c_str(), value.data(), &size) == ESP_OK;
  }
  nvs_close(handle);
  return ok;
}

bool NvsStorage::erase(std::string_view key) {
  nvs_handle_t handle;
  if (nvs_open(space_, NVS_READWRITE, &handle) != ESP_OK) return false;
  const std::string name(key);
  bool ok = nvs_erase_key(handle, name.c_str()) == ESP_OK && nvs_commit(handle) == ESP_OK;
  nvs_close(handle);
  return ok;
}

}  // namespace osc
