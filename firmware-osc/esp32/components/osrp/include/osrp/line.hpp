// SPDX-License-Identifier: GPL-3.0-or-later
//
// OSRP lines: reading and writing one line with its checksum, as section 2
// of the OSRP specification (https://github.com/element54/osrp) says.

#pragma once

#include <cstdint>
#include <string>
#include <string_view>
#include <vector>

namespace osrp {

/// The longest line, without its line end.
constexpr std::size_t kMaxLine = 255;

enum class Kind : uint8_t { Command, Response, Event, Ack, Nack, Tick, Log };

enum class LineError : uint8_t {
  None,
  BadCrc,
  Empty,
  BadKind,
  BadNumber,
  NoWord,
  BadField,
  BadQuote,
  TooLong,
};

/// The code of an error, as the test vectors name it.
const char* error_code(LineError error);

/// CRC-16/CCITT-FALSE over `bytes`.
uint16_t crc16(std::string_view bytes, uint16_t crc = 0xFFFF);

struct Line {
  Kind kind = Kind::Command;
  /// 0 for ticks and log lines, which have none.
  uint32_t number = 0;
  /// The fields after the kind, quoted strings unquoted.
  std::vector<std::string> fields;

  /// Reads `text` (without its line end) into `line`.
  static LineError parse(std::string_view text, Line& line);

  /// The line as sent, with its checksum, without the line end.
  std::string encode() const;
};

/// Whether `text` can be sent as a bare token.
bool is_token(std::string_view text);

/// `field` as sent: bare if it can be, else quoted, after its `key=` if it
/// has one.
std::string quote(std::string_view field);

}  // namespace osrp
