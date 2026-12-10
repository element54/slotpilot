// SPDX-License-Identifier: GPL-3.0-or-later

#include <sys/socket.h>

#include <algorithm>

#include "esp_log.h"
#include "freertos/stream_buffer.h"
#include "links.hpp"
#include "lwip/sockets.h"
#include "messages.hpp"

namespace osc {

namespace {

constexpr const char* kTag = "osc-tcp";
constexpr uint16_t kPort = 7350;

/// What the core sends, picked up by the TCP task.
StreamBufferHandle_t outgoing;

bool send_all(int fd, const char* data, std::size_t size) {
  while (size > 0) {
    const int n = send(fd, data, size, 0);
    if (n <= 0) return false;
    data += n;
    size -= static_cast<std::size_t>(n);
  }
  return true;
}

int listen_on(uint16_t port) {
  const int fd = socket(AF_INET, SOCK_STREAM, IPPROTO_IP);
  const int yes = 1;
  setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &yes, sizeof yes);
  sockaddr_in address = {};
  address.sin_family = AF_INET;
  address.sin_port = htons(port);
  address.sin_addr.s_addr = htonl(INADDR_ANY);
  if (bind(fd, reinterpret_cast<sockaddr*>(&address), sizeof address) != 0 ||
      listen(fd, 1) != 0) {
    ESP_LOGE(kTag, "cannot listen on port %u", port);
    close(fd);
    return -1;
  }
  return fd;
}

void tcp_task(void*) {
  const int server = listen_on(kPort);
  if (server < 0) vTaskDelete(nullptr);
  int client = -1;
  LineSplitter lines(Source::Tcp);
  char buffer[256];
  auto drop = [&]() {
    if (client < 0) return;
    close(client);
    client = -1;
    post(HostMessage::Kind::Closed, Source::Tcp);
  };
  for (;;) {
    fd_set readable;
    FD_ZERO(&readable);
    FD_SET(server, &readable);
    if (client >= 0) FD_SET(client, &readable);
    // Short, so what the core sends goes out soon.
    timeval wait = {0, 4000};
    const int ready = select(std::max(server, client) + 1, &readable, nullptr, nullptr, &wait);
    if (ready > 0 && FD_ISSET(server, &readable)) {
      const int accepted = accept(server, nullptr, nullptr);
      if (accepted >= 0) {
        drop();
        client = accepted;
        const int yes = 1;
        setsockopt(client, IPPROTO_TCP, TCP_NODELAY, &yes, sizeof yes);
        timeval timeout = {1, 0};
        setsockopt(client, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof timeout);
        // Bytes the core still sends to the old host may reach the new one;
        // a torn line fails its checksum and is dropped there.
        lines.clear();
        post(HostMessage::Kind::Opened, Source::Tcp);
      }
    }
    if (ready > 0 && client >= 0 && FD_ISSET(client, &readable)) {
      const int n = recv(client, buffer, sizeof buffer, 0);
      if (n <= 0) {
        drop();
      } else {
        lines.feed(buffer, static_cast<std::size_t>(n));
      }
    }
    std::size_t n;
    while ((n = xStreamBufferReceive(outgoing, buffer, sizeof buffer, 0)) > 0) {
      if (client >= 0 && !send_all(client, buffer, n)) drop();
    }
  }
}

}  // namespace

void start_tcp() {
  outgoing = xStreamBufferCreate(8192, 1);
  xTaskCreate(tcp_task, "osc-tcp", 4096, nullptr, 5, nullptr);
}

void tcp_send(std::string_view text) {
  // A host that does not read loses what does not fit; it asks again.
  xStreamBufferSend(outgoing, text.data(), text.size(), 0);
}

}  // namespace osc
