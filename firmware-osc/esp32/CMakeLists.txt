# SPDX-License-Identifier: GPL-3.0-or-later
#
# OSC firmware for the ESP32-C3: `idf.py set-target esp32c3 build`.
# The OSRP core is in components/osrp; its host tests are in host/.
cmake_minimum_required(VERSION 3.22)

set(PROJECT_VER "0.1.0")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
project(osc)
