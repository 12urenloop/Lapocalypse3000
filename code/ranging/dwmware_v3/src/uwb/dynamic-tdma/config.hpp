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
    constexpr uint32_t superframe_duration_ms = superframe_duration_ticks / MS_TO_DWT_TIME;
    constexpr uint8_t slot_bitmap_bytes = (n_slots + 7) / 8;
    constexpr uint32_t slot_used_window_superframes = 3;
    constexpr uint64_t slot_used_window_ticks = slot_used_window_superframes * superframe_duration_ticks;
    constexpr uint32_t tag_slot_expiry_superframes = n_anchors + 1;
    constexpr uint64_t tag_slot_expiry_ticks = tag_slot_expiry_superframes * superframe_duration_ticks;
    constexpr uint32_t anchor_sync_wait_base_ms = n_anchors * superframe_duration_ms + 200;
    constexpr uint32_t anchor_sync_wait_step_ms = superframe_duration_ms + 200;
}

struct AnchorInfo{
    uint64_t lastRX;
    float RSSI_sum; // for calculating rolling mean
    uint8_t slots_reserved[DynMac::n_anchors / 8 + 1];

    AnchorInfo(){
        lastRX = 0;
        RSSI_sum = 0.0f;
        for(int i = 0; i < sizeof(slots_reserved) / sizeof(uint8_t); i++){
            slots_reserved[i] = 0;
        }
    }
};

// Anchor-side slot usage table: one flat entry per superframe slot for O(1)
// lookup/update. `lastRX` is the mesh time (DWT ticks) the slot was last used.
struct TagSlotInfo{
    uint64_t lastRX;
    uint8_t tag; // tag short address, 0 = never used

    TagSlotInfo() : lastRX(0), tag(0) {}
};