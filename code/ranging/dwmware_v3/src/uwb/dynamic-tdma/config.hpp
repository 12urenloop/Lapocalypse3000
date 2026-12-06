#pragma once
#include <Arduino.h>
#include <Dw3000/src/dw3000.h>

#define MS_TO_DWT_TIME 249601 //249 600.639

#define PRINTVAR(x) Serial.println(String(#x) + " = " + String(x))
#define PRINTVARHEX(x) Serial.println(String(#x) + " = " + String(x, HEX))

namespace DynMac{
    constexpr uint32_t n_anchors = 7;
    constexpr uint64_t slot_duration_ticks = 8 * MS_TO_DWT_TIME; 
    constexpr uint32_t n_slots = 50;
    constexpr uint64_t superframe_duration_ticks = slot_duration_ticks * n_slots;
}