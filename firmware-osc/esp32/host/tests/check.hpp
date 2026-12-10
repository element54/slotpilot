// SPDX-License-Identifier: GPL-3.0-or-later
//
// A test runner small enough to need nothing but the standard library.

#pragma once

#include <functional>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

namespace check {

struct Test {
  const char* name;
  std::function<void()> body;
};

std::vector<Test>& tests();
void fail(const char* file, int line, const std::string& message);

struct Register {
  Register(const char* name, std::function<void()> body) { tests().push_back({name, body}); }
};

template <typename A, typename B>
void equal(const A& actual, const B& expected, const char* file, int line, const char* text) {
  if (!(actual == expected)) {
    std::ostringstream message;
    message << text << ": got [" << actual << "], expected [" << expected << "]";
    fail(file, line, message.str());
  }
}

}  // namespace check

#define CHECK_CAT2(a, b) a##b
#define CHECK_CAT(a, b) CHECK_CAT2(a, b)
#define TEST(name)                                                                  \
  static void name();                                                               \
  static check::Register CHECK_CAT(register_, name)(#name, name);                   \
  static void name()
#define CHECK(condition)                                                          \
  do {                                                                            \
    if (!(condition)) check::fail(__FILE__, __LINE__, "failed: " #condition);     \
  } while (0)
#define CHECK_EQ(actual, expected) \
  check::equal((actual), (expected), __FILE__, __LINE__, #actual " == " #expected)
