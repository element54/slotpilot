# CMake generated Testfile for 
# Source directory: /home/element/Desktop/projects/slotpilot/firmware-osc/esp32/host
# Build directory: /home/element/Desktop/projects/slotpilot/build/osc-host
# 
# This file includes the relevant testing commands required for 
# testing this directory and lists subdirectories to be tested as well.
add_test(osrp_tests "/home/element/Desktop/projects/slotpilot/build/osc-host/osrp_tests")
set_tests_properties(osrp_tests PROPERTIES  _CMAKE_TEST_BUILD_DEPENDS "/home/element/Desktop/projects/slotpilot/build/osc-host/osrp_tests" _BACKTRACE_TRIPLES "/home/element/Desktop/projects/slotpilot/firmware-osc/esp32/host/CMakeLists.txt;24;add_test;/home/element/Desktop/projects/slotpilot/firmware-osc/esp32/host/CMakeLists.txt;0;")
subdirs("osrp")
