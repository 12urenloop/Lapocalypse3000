#pragma once
#ifndef INFOSTRING
#define INFOSTRING "LP3K device"
#endif

#include "env/anchorconfig.hpp"
#include "espnow_reporter.hpp"
#include "serial_commands.hpp"
#include "uwb/SSTWR_initiator_uwbsync.hpp"

inline constexpr uint32_t kRangingIntervalMs = 24;
inline constexpr uint32_t kReportIntervalMs = 175;

inline SSTWR_Initiator::Config anchor_config = {
    kRangingIntervalMs,
    kRangingIntervalMs / kAnchorCount,
    true,
};
inline SSTWR_Initiator uwb_initiator(anchor_config);
inline unsigned long last_report_ms = 0;
inline String serial_buffer;
inline bool uwb_enabled = true;


inline void anchor_setup()
{
#if BOARD == DWM3001C
    Serial.setPins(15, 19);
#endif

    Serial.begin(115200);
    Serial.println("LAPOCALYPSE3000 ANCHOR");
    Serial.printf("ANCHOR ID: %u\n", ANCHOR_ID);
    Serial.printf("BOARD ID: %u\n", BOARD);

    uwb_initiator.setup();
    setup_espnow();
    esp_now_register_recv_cb(anchorOnReceive);
}

inline void anchor_loop()
{
    if (uwb_enabled)
    {
        uwb_initiator.slotted_loop();
    }
    else
    {
        delay(1000);
        Serial.println("send RESET to turn on UWB");
    }

    serial_commands::process(Serial, serial_buffer, INFOSTRING);

    const unsigned long now = millis();
    if (now - last_report_ms < kReportIntervalMs)
    {
        return;
    }

    delay(ANCHOR_ID);
    sendData(uwb_initiator.tagIDs,
             uwb_initiator.distances,
             uwb_initiator.getAddress() - 0xA0);
    last_report_ms = now;
}

inline void firmware_setup()
{
    anchor_setup();
}

inline void firmware_loop()
{
    anchor_loop();
}
