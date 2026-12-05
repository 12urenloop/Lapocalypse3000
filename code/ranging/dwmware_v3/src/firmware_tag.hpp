#pragma once

#include <Arduino.h>

#include "env/tagconfig.hpp"
#include "serial_commands.hpp"
#include "uwb/uwb_mac.hpp"

#ifndef INFOSTRING
#define INFOSTRING "LP3K device"
#endif

#ifndef TAG_ID
#define TAG_ID 0
#endif

#if defined(LP3K_UWB_MAC_DYNAMIC)
// dynamic-tdma: roles flipped -> tag acts as initiator
#include "uwb/dynamic-tdma/tag_ranging.hpp"

inline constexpr uint32_t kRangingIntervalMs = 24;

inline SSTWR_Initiator::Config tag_config = {
    kRangingIntervalMs,
    kRangingIntervalMs,
    true,
};
inline SSTWR_Initiator uwb_initiator(tag_config);
inline String serial_buffer;

inline void tag_setup()
{
#if defined(ARDUINO_ARCH_NRF52)
    NRF_NVMC->ICACHECNF = NVMC_ICACHECNF_CACHEEN_Enabled;
    NRF_POWER->DCDCEN = 1;
#endif

    Serial.begin(115200);
    Serial.println("LAPOCALYPSE3000 TAG");
    Serial.printf("TAG ID: %u\n", TAG_ID);
    Serial.printf("BOARD ID: %u\n", BOARD);
    Serial.println("UWB MAC: dynamic-tdma (tag=initiator)");

    uwb_initiator.setup();
    Serial.println("entering loop");
}

inline void tag_loop()
{
    serial_commands::process(Serial, serial_buffer, INFOSTRING);
    uwb_initiator.slotted_loop();
}

#else
// simple-tdma (default): tag acts as responder (original behavior)
#include "uwb/simple-tdma/SSTWR_responder_uwbsync.hpp"

inline SSTWR_Responder uwb_responder({standard_dwconfig});
inline String serial_buffer;

inline void tag_setup()
{
#if defined(ARDUINO_ARCH_NRF52)
    NRF_NVMC->ICACHECNF = NVMC_ICACHECNF_CACHEEN_Enabled;
    NRF_POWER->DCDCEN = 1;
#endif

    Serial.begin(115200);
    Serial.println("LAPOCALYPSE3000 TAG");
    Serial.printf("TAG ID: %u\n", TAG_ID);
    Serial.printf("BOARD ID: %u\n", BOARD);
    Serial.println("UWB MAC: simple-tdma (tag=responder)");

    uwb_responder.setup();
    Serial.println("entering loop");
}

inline void tag_loop()
{
    serial_commands::process(Serial, serial_buffer, INFOSTRING);
    uwb_responder.loop();
}
#endif

inline void firmware_setup()
{
    tag_setup();
}

inline void firmware_loop()
{
    tag_loop();
}
