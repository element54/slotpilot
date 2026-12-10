// SPDX-License-Identifier: GPL-3.0-or-later

#pragma once

#include <string>
#include <string_view>

#include "osrp/device.hpp"

namespace osc {

/// Opens the NVS partition, erasing it if it has no room or an older
/// layout. Call once before anything else uses NVS.
void init_nvs();

/// Values in one NVS namespace, as blobs.
class NvsStorage : public osrp::Storage {
 public:
  explicit NvsStorage(const char* space) : space_(space) {}
  bool save(std::string_view key, std::string_view value) override;
  bool load(std::string_view key, std::string& value) override;
  bool erase(std::string_view key) override;

 private:
  const char* space_;
};

}  // namespace osc
