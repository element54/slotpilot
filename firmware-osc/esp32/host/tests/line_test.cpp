// SPDX-License-Identifier: GPL-3.0-or-later
//
// The line layer against the test vectors that the host's connector uses
// too, so that both ends read lines alike.

#include <fstream>
#include <string>
#include <vector>

#include "check.hpp"
#include "osrp/line.hpp"

namespace {

std::vector<std::vector<std::string>> rows(const std::string& file) {
  std::ifstream in(std::string(OSRP_VECTORS) + "/" + file);
  CHECK(in.good());
  std::vector<std::vector<std::string>> result;
  std::string text;
  while (std::getline(in, text)) {
    if (!text.empty() && text[0] == '#') continue;
    if (text.empty()) continue;
    std::vector<std::string> columns;
    std::size_t start = 0;
    for (;;) {
      const std::size_t tab = text.find('\t', start);
      columns.push_back(text.substr(start, tab - start));
      if (tab == std::string::npos) break;
      start = tab + 1;
    }
    result.push_back(columns);
  }
  return result;
}

std::string hex4(uint16_t value) {
  static const char kHex[] = "0123456789ABCDEF";
  std::string text;
  for (int shift = 12; shift >= 0; shift -= 4) text.push_back(kHex[(value >> shift) & 0xF]);
  return text;
}

const char kKinds[] = {'C', 'R', 'E', 'A', 'N', 'T', 'L'};

}  // namespace

TEST(crc_matches_the_vectors) {
  const auto all = rows("crc.tsv");
  CHECK(all.size() >= 5);
  for (const auto& row : all) {
    const std::string text = row.size() > 1 ? row[1] : "";
    CHECK_EQ(hex4(osrp::crc16(text)), row[0]);
  }
}

TEST(lines_are_read_as_the_vectors_say) {
  int ok = 0;
  int err = 0;
  for (const auto& row : rows("lines.tsv")) {
    osrp::Line line;
    const std::string& text = row.size() > 1 ? row[1] : std::string();
    const osrp::LineError error = osrp::Line::parse(text, line);
    if (row[0] == "ok") {
      ++ok;
      CHECK_EQ(std::string(osrp::error_code(error)), std::string("none"));
      if (error != osrp::LineError::None) continue;
      CHECK_EQ(std::string(1, kKinds[static_cast<int>(line.kind)]), row[2]);
      CHECK_EQ(line.number == 0 ? std::string("-") : std::to_string(line.number), row[3]);
      std::string joined;
      for (std::size_t i = 0; i < line.fields.size(); ++i) {
        if (i > 0) joined += "|";
        joined += line.fields[i];
      }
      CHECK_EQ(joined, row.size() > 4 ? row[4] : std::string());
      // Written and read again, it is the same line (unless the checksum
      // makes it too long, as with the longest line allowed).
      if (line.encode().size() > osrp::kMaxLine) continue;
      osrp::Line again;
      CHECK(osrp::Line::parse(line.encode(), again) == osrp::LineError::None);
      CHECK(again.fields == line.fields);
      CHECK(again.number == line.number);
    } else {
      ++err;
      CHECK_EQ(std::string(osrp::error_code(error)), row[2]);
    }
  }
  CHECK(ok > 10);
  CHECK(err > 10);
}

TEST(fields_are_quoted_only_when_they_must_be) {
  CHECK_EQ(osrp::quote("io"), std::string("io"));
  CHECK_EQ(osrp::quote("name=Bahn Keller"), std::string("name=\"Bahn Keller\""));
  CHECK_EQ(osrp::quote("say \"hi\""), std::string("\"say \\\"hi\\\"\""));
  CHECK_EQ(osrp::quote(""), std::string("\"\""));
  CHECK_EQ(osrp::quote("name="), std::string("name="));
}
