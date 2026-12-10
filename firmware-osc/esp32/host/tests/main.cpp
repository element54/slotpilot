// SPDX-License-Identifier: GPL-3.0-or-later

#include "check.hpp"

namespace check {

namespace {
int failures = 0;
}

std::vector<Test>& tests() {
  static std::vector<Test> all;
  return all;
}

void fail(const char* file, int line, const std::string& message) {
  ++failures;
  std::cerr << file << ":" << line << ": " << message << "\n";
}

}  // namespace check

int main(int argc, char** argv) {
  int run = 0;
  for (const check::Test& test : check::tests()) {
    if (argc > 1 && std::string(test.name).find(argv[1]) == std::string::npos) continue;
    const int before = check::failures;
    test.body();
    ++run;
    std::cout << (check::failures == before ? "ok   " : "FAIL ") << test.name << "\n";
  }
  std::cout << run << " tests, " << check::failures << " failures\n";
  return check::failures == 0 ? 0 : 1;
}
