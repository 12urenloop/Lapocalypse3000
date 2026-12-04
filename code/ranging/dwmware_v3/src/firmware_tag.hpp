#pragma once

#include <Arduino.h>

#include "env/tagconfig.hpp"
#include "serial_commands.hpp"
#include "uwb/SSTWR_responder_uwbsync.hpp"

#ifndef INFOSTRING
#define INFOSTRING "NODEVINFOSET"
#endif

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

    uwb_responder.setup();
    Serial.println("entering loop");
}

inline void tag_loop()
{
    serial_commands::process(Serial, serial_buffer, INFOSTRING);
    uwb_responder.loop();
}

inline void firmware_setup()
{
    tag_setup();
}

inline void firmware_loop()
{
    tag_loop();
}
