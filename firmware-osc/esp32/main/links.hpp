// SPDX-License-Identifier: GPL-3.0-or-later
//
// The two ways a host reaches the device: USB Serial/JTAG and TCP. Each
// runs a task of its own that posts lines to the core; the core sends with
// the functions here, only to the link whose host it talks to.

#pragma once

#include <string_view>

namespace osc {

void start_usb();
/// Whether a USB host is there (it polls the port).
bool usb_connected();
void usb_send(std::string_view text);

/// Listens on TCP port 7350, one connection at a time: a new one replaces
/// the old.
void start_tcp();
void tcp_send(std::string_view text);

}  // namespace osc
