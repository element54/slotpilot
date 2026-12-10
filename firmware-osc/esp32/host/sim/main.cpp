// SPDX-License-Identifier: GPL-3.0-or-later
//
// osc_sim: the firmware's OSRP core on the host, listening on TCP, so a
// host such as SlotPilot can be tried without a board. Pins are simulated;
// commands typed on stdin change the inputs:
//
//   p <pin>        a car passes: the pin goes low for 3 ms
//   l <pin>        the pin goes low (and stays)
//   h <pin>        the pin goes high
//   q              quit
//
// Usage: osc_sim [port]   (default 7350)

#include <arpa/inet.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

#include "osrp/device.hpp"

using osrp::Level;
using osrp::Micros;

namespace {

Micros now_us() {
  static const auto start = std::chrono::steady_clock::now();
  return static_cast<Micros>(std::chrono::duration_cast<std::chrono::microseconds>(
                                 std::chrono::steady_clock::now() - start)
                                 .count());
}

const char* text(Level level) {
  return level == Level::High ? "H" : "L";
}

/// Pins as wired on the bench: inputs idle high (pull-ups), outputs printed.
class SimHardware : public osrp::Hardware {
 public:
  void make_input(uint8_t pin, osrp::Pull) override {
    outputs_.erase(pin);
    if (!levels_.count(pin)) levels_[pin] = Level::High;
  }
  void make_output(uint8_t pin, Level level) override {
    outputs_[pin] = true;
    write(pin, level);
  }
  void release(uint8_t pin) override { outputs_.erase(pin); }
  void write(uint8_t pin, Level level) override {
    if (levels_.count(pin) && levels_[pin] == level) return;
    levels_[pin] = level;
    std::cout << "  output " << int(pin) << " = " << text(level) << std::endl;
  }
  Level read(uint8_t pin) override { return levels_.count(pin) ? levels_[pin] : Level::High; }
  void set(uint8_t pin, Level level) { levels_[pin] = level; }

 private:
  std::map<uint8_t, Level> levels_;
  std::map<uint8_t, bool> outputs_;
};

class MemoryStorage : public osrp::Storage {
 public:
  bool save(std::string_view key, std::string_view value) override {
    values_[std::string(key)] = std::string(value);
    return true;
  }
  bool load(std::string_view key, std::string& value) override {
    auto found = values_.find(std::string(key));
    if (found == values_.end()) return false;
    value = found->second;
    return true;
  }
  bool erase(std::string_view key) override { return values_.erase(std::string(key)) > 0; }

 private:
  std::map<std::string, std::string> values_;
};

/// The pins of an ESP32-C3 that a track can use.
std::vector<osrp::PinInfo> pins() {
  std::vector<osrp::PinInfo> all;
  for (uint8_t id : {1, 3, 4, 5, 6, 7, 10, 20, 21}) {
    all.push_back({id, "GPIO" + std::to_string(id), true, true, true, true});
  }
  return all;
}

bool send_all(int fd, const std::string& text) {
  std::size_t sent = 0;
  while (sent < text.size()) {
    const ssize_t n = ::send(fd, text.data() + sent, text.size() - sent, MSG_NOSIGNAL);
    if (n <= 0) return false;
    sent += static_cast<std::size_t>(n);
  }
  return true;
}

}  // namespace

int main(int argc, char** argv) {
  const int port = argc > 1 ? std::atoi(argv[1]) : 7350;
  const int server = ::socket(AF_INET, SOCK_STREAM, 0);
  const int yes = 1;
  ::setsockopt(server, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
  sockaddr_in address{};
  address.sin_family = AF_INET;
  address.sin_addr.s_addr = htonl(INADDR_ANY);
  address.sin_port = htons(static_cast<uint16_t>(port));
  if (::bind(server, reinterpret_cast<sockaddr*>(&address), sizeof address) != 0 ||
      ::listen(server, 1) != 0) {
    std::perror("osc_sim: listen");
    return 1;
  }

  SimHardware hardware;
  MemoryStorage storage;
  osrp::Device device({"0.1.0-sim", "host-sim", "05C0510A70", static_cast<uint32_t>(now_us() ^ 0x5EED)},
                      pins(), hardware, &storage);
  device.begin(now_us());
  std::cout << "osc_sim: OSRP on TCP port " << port << "; p/l/h <pin>, q to quit" << std::endl;

  int client = -1;
  std::string received;
  std::vector<std::pair<Micros, uint8_t>> releases;  // pins going high again
  for (;;) {
    std::vector<pollfd> watched = {{server, POLLIN, 0}, {STDIN_FILENO, POLLIN, 0}};
    if (client >= 0) watched.push_back({client, POLLIN, 0});
    ::poll(watched.data(), watched.size(), 2);
    const Micros now = now_us();

    if (watched[0].revents & POLLIN) {
      const int accepted = ::accept(server, nullptr, nullptr);
      if (accepted >= 0) {
        // One connection at a time: a new one replaces the old.
        if (client >= 0) {
          ::close(client);
          device.closed(now);
        }
        client = accepted;
        ::setsockopt(client, IPPROTO_TCP, TCP_NODELAY, &yes, sizeof yes);
        received.clear();
        device.opened(now);
        std::cout << "osc_sim: host connected" << std::endl;
      }
    }
    if (watched[1].revents & POLLIN) {
      std::string line;
      if (!std::getline(std::cin, line) || line == "q") break;
      std::istringstream words(line);
      std::string what;
      int pin = 0;
      words >> what >> pin;
      if (pin < 1 || pin > 64) {
        std::cout << "p|l|h <pin>, or q" << std::endl;
      } else {
        const uint8_t id = static_cast<uint8_t>(pin);
        const Level level = what == "h" ? Level::High : Level::Low;
        hardware.set(id, level);
        device.edge(id, level, now);
        if (what == "p") releases.emplace_back(now + 3000, id);
      }
    }
    if (client >= 0 && watched.size() > 2 && (watched[2].revents & (POLLIN | POLLHUP | POLLERR))) {
      char buffer[512];
      const ssize_t n = ::recv(client, buffer, sizeof buffer, 0);
      if (n <= 0) {
        ::close(client);
        client = -1;
        device.closed(now);
        std::cout << "osc_sim: host gone" << std::endl;
      } else {
        received.append(buffer, static_cast<std::size_t>(n));
        std::size_t end;
        while ((end = received.find('\n')) != std::string::npos) {
          device.receive(std::string_view(received).substr(0, end), now);
          received.erase(0, end + 1);
        }
      }
    }
    for (auto it = releases.begin(); it != releases.end();) {
      if (now >= it->first) {
        hardware.set(it->second, Level::High);
        device.edge(it->second, Level::High, it->first);
        it = releases.erase(it);
      } else {
        ++it;
      }
    }
    device.poll(now);
    const std::string output = device.take_output();
    if (client >= 0 && !output.empty() && !send_all(client, output)) {
      ::close(client);
      client = -1;
      device.closed(now);
    }
  }
  if (client >= 0) ::close(client);
  ::close(server);
  return 0;
}
