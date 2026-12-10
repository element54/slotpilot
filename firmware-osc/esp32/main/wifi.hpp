// SPDX-License-Identifier: GPL-3.0-or-later
//
// Wi-Fi: joins the network stored in NVS. Without one, or when it cannot
// join for 20 s, it opens an access point of its own, "OSC-<last four of
// the uid>", with a page at http://192.168.4.1/ to enter the network.
// Holding the BOOT button for 5 s forgets the network. Once joined, it
// announces the device by mDNS as the OSRP specification says.

#pragma once

#include <string>

#include "osrp/device.hpp"

namespace osc {

void start_wifi(const osrp::Identity& identity, const std::string& name);

/// The device's name changed: announce the new one.
void announce_name(const std::string& name);

}  // namespace osc
