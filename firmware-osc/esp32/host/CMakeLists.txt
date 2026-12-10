# Tests of the firmware's OSRP core on the host, against the language-neutral
# test vectors in the osrp/ submodule's test-vectors, and a simulator that
# speaks OSRP over TCP for trying a host without a board.
#
#   cmake -S firmware-osc/esp32/host -B build/osc-host
#   cmake --build build/osc-host
#   ctest --test-dir build/osc-host --output-on-failure
cmake_minimum_required(VERSION 3.16)
project(osc_host CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
  add_compile_options(-Wall -Wextra -Werror)
endif()

add_subdirectory(../components/osrp osrp)

enable_testing()
add_executable(osrp_tests tests/main.cpp tests/line_test.cpp tests/device_test.cpp)
target_link_libraries(osrp_tests PRIVATE osrp)
target_compile_definitions(osrp_tests PRIVATE
  OSRP_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../osrp/test-vectors")
add_test(NAME osrp_tests COMMAND osrp_tests)

if(UNIX)
  add_executable(osc_sim sim/main.cpp)
  target_link_libraries(osc_sim PRIVATE osrp)
endif()
