# The OSRP core of the firmware: lines and the device's side of a session,
# without any hardware. Built as an ESP-IDF component on the device and as
# a plain library for the tests on the host (see ../../host).
set(OSRP_SOURCES src/line.cpp src/device.cpp)

if(ESP_PLATFORM)
  idf_component_register(SRCS ${OSRP_SOURCES} INCLUDE_DIRS include)
else()
  add_library(osrp STATIC ${OSRP_SOURCES})
  target_include_directories(osrp PUBLIC include)
  target_compile_features(osrp PUBLIC cxx_std_17)
endif()
