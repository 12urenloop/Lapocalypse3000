#pragma once

#include "uwb/UWB_common.hpp"
#include "env/anchorconfig.hpp"
#include "env/tagconfig.hpp"
#include "util/device_address.hpp"
#if defined(ARDUINO_ARCH_ESP32)
#include <WiFi.h>
#endif

#define RESP_RX_TIMEOUT_UUS 400

#ifndef UWB_DEBUG
#define UWB_DEBUG true
#endif

#ifndef ANCHOR_ID
#define ANCHOR_ID 0x0
#endif

#ifndef TAG_ID
#define TAG_ID 1
#endif

#include "uwb/ranging_types.hpp"
#include "util/static_map.hpp"
#include "uwb/dynamic-tdma/config.hpp"

inline constexpr size_t tag_count = N_TAGS;

constexpr ct::Entry<uint64_t, uint8_t> entries[] = {
    {0xEDA70CC27E5, 0xB1},
    {0x36EED12781C5, 0xB2},
    {0x45D43AA59735, 0xB3},
    {0xB95D7F07FC50, 0xB4},
};

inline constexpr auto idmap = ct::make_static_map(entries);

/* Frames used in the ranging process. See NOTE 3 below. */
// layout: sender, receiver, message code, seq number 2 bytes, UWB sys timestamp 4 bytes.
// uint8_t tx_poll_msg[] = {0x0 + ANCHOR_ID, 0xA1, 0xE0, 0, 0, 1, 2, 3, 4, 0, 0};

// layout: sender, receiver, marker id, timestamp 4 bytes, unused 2 bytes.
uint8_t tx_marker_msg[] = {0x0 + ANCHOR_ID, ANCHORBROADCAST, 0xE5, 0, 0, 0, 0, 0, 0};
// layout: sender, receiver, message code, response delay 4 bytes, seq number 2 bytes, UWB sys timestamp 4 bytes.

BeaconPacket *rxbeacon;

AnchorInfo anchorinfos[DynMac::n_anchors];

uint16_t primes[20] = {2, 3, 5, 7, 11, 13, 17, 19, 23, 29,
                       31, 37, 41, 43, 47, 53, 59, 61, 67, 71};

uint8_t expected_sender = 0x0;
class SSTWR_Initiator : UWB_Common
{
public:
    uint64_t nextSlot_us;

    byte tagIDs[N_TAGS] = TAG_IDS; // array of size ntags
    TagState distances[N_TAGS];    // array of size ntags
    unsigned short target_tag_ix = 0;

    struct Config
    {
        uint32_t slotIntervalMS;
        uint32_t slotOffsetMS;
        bool enable_marks;
    };
    uint32_t mySlotOffsetMS;

    Config anchorConfig;
    uint32_t status_reg;
    uint32_t lastReceive;
    bool workingReceive;
    uint32_t lastloop = millis();
    uint32_t failedTXs = 0;

    uint8_t mySlots[DynMac::n_slots / 8 + 1];
    uint64_t synctime;
    uint64_t superframe_seq;
    uint32_t nextslot;
    uint8_t lastAnchorIndex = 0; // last index in anchorinfos ranged to
    bool db_buf1 = false;        // tracks active DW3000 double-buffer index (starts at buffer 0)
    bool synced = false;         // stays RX-only until first valid anchor beacon is received

    enum RXState
    {
        None,
        BeaconListen,
        RangeSlot
    };

    RXState rxState = RXState::None;

    SSTWR_Initiator(Config config) : anchorConfig(config)
    {
        UWB_Common::config = {standard_dwconfig, true};

        for (int i = 0; i < N_TAGS; i++)
        {
            for (int j = 0; j < DISTBUFSIZE; j++)
                distances[i].distances[j] = -10.0;
        }

        target_tag_ix = 0;
        workingReceive = false;

        for (size_t i = 0; i < sizeof(mySlots); i++)
        {
            mySlots[i] = 0;
        }
    }

    void setup()
    {
        UWB_Common::setup();

        /* Set expected response's delay and timeout. See NOTE 1 and 5 below.
         * As this example only handles one incoming frame with always the same delay and timeout, those values can be set here once for all. */
        dwt_setrxaftertxdelay(POLL_TX_TO_RESP_RX_DLY_UUS);
        dwt_setrxtimeout(RESP_RX_TIMEOUT_UUS);

        dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO);
        dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL);
        db_buf1 = false;

        unsigned int rx_timeout = 7000;
        dwt_write32bitreg(RX_FWTO_ID, rx_timeout);
        RangeSlot::rangemsg.msgtype = RangeInit;

#if defined(ARDUINO_ARCH_ESP32)
        WiFi.mode(WIFI_MODE_STA);
#endif
        uint64_t wifimac = getDeviceAddress();

        auto addresslookup = idmap.find(wifimac);
        if (addresslookup == nullptr)
        {
            Serial.print("could not find address for MAC ");
            Serial.print((uint32_t)(wifimac >> 32), HEX);
            Serial.println((uint32_t)wifimac, HEX);
            UWB_Common::config.address = 0xB0 + TAG_ID;
        }
        else
        {
            UWB_Common::config.address = *addresslookup;
        }
        Serial.print("[INIT] tag address=0x");
        Serial.println(UWB_Common::config.address, HEX);

        uint32_t mySlot = (UWB_Common::config.address - 0xA0) - 1;
        mySlotOffsetMS = mySlot * anchorConfig.slotOffsetMS;
        RangeSlot::rangemsg.sender = UWB_Common::config.address; // set sender
        RangeSlot::rangemsg.receiver = 0xA1;
        tx_marker_msg[0] = UWB_Common::config.address;

        mySlots[config.address - 0xB0] = 0xFF; // placeholder

        for (int i = 0; i < DynMac::n_anchors; i++)
        {
            anchorinfos[i].lastRX = 0;
        }

        synced = false;
        Serial.println("[SYNC] tag waiting for beacon");

        // only disable RX led (green)
        // dwt_write32bitreg(GPIO_MODE_ID, (0b001 << 18) | (0b001 << 15) | (0b001 << 12) | (0b001 << 9) | (0b000 << 6) | (0b001 << 3) | (0b001 << 0));
    }

    uint8_t getAddress()
    {
        return UWB_Common::config.address;
    }

    uint32_t lastms = 0;

    void slotted_loop()
    {
        common_loop();

        uint32_t systime = dwt_readsystimestamphi32();
        synctime = ts_sync_base + (uint64_t)systime;
        superframe_seq = synctime / DynMac::superframe_duration_ticks;

        nextslot = (uint32_t)(synctime - (superframe_seq * DynMac::superframe_duration_ticks)) / DynMac::slot_duration_ticks + 1;

        if (synced && isMySlot(nextslot))
        {
            rangeSlot();
        }

        beacon_listen();
    }

    bool is_rx_active()
    {
        uint32_t state = dwt_read32bitreg(SYS_STATE_LO_ID);

        uint8_t rx_state = (state >> 8) & 0x0F;

        return rx_state != 0x00;
    }

    bool isMySlot(uint32_t slot)
    {
        return ((mySlots[slot / 8] >> (slot % 8)) & 0x01) == 1;
    }

    bool hasActiveRxFrame(uint8_t rxstatus) const
    {
        return (rxstatus & (RDB_STATUS_RXFCG0_BIT_MASK | RDB_STATUS_RXFCG1_BIT_MASK)) != 0;
    }

    void syncDbBufferToStatus(uint8_t rxstatus)
    {
        if (db_buf1 && (rxstatus & RDB_STATUS_RXFCG1_BIT_MASK))
            return;
        if (!db_buf1 && (rxstatus & RDB_STATUS_RXFCG0_BIT_MASK))
            return;
        if ((rxstatus & RDB_STATUS_RXFCG0_BIT_MASK) || (rxstatus & RDB_STATUS_RXFCG1_BIT_MASK))
        {
            dwt_signal_rx_buff_free();
            db_buf1 = !db_buf1;
        }
    }

    uint32_t readDbRxFrameLen() const
    {
        uint16_t finfo16 = db_buf1
                               ? dwt_read16bitoffsetreg(INDIRECT_POINTER_B_ID, 0)
                               : dwt_read16bitoffsetreg(BUF0_RX_FINFO, 0);
        return finfo16 & RXFLEN_MASK;
    }

    void readDbRxTimestamps(uint32_t &lo32, uint32_t &hi32) const
    {
        uint8_t ts[RX_TIME_RX_STAMP_LEN];
        dwt_readrxtimestamp(ts);
        lo32 = (uint32_t)ts[0] | ((uint32_t)ts[1] << 8) | ((uint32_t)ts[2] << 16) | ((uint32_t)ts[3] << 24);
        hi32 = (uint32_t)ts[1] | ((uint32_t)ts[2] << 8) | ((uint32_t)ts[3] << 16) | ((uint32_t)ts[4] << 24);
    }

    void releaseDbRxBuffer()
    {
        dwt_write8bitoffsetreg(
            RDB_STATUS_ID,
            0,
            db_buf1 ? RDB_STATUS_CLEAR_BUFF1_EVENTS : RDB_STATUS_CLEAR_BUFF0_EVENTS);
        dwt_signal_rx_buff_free();
        db_buf1 = !db_buf1;
    }

    struct RangeSlot
    {
        inline static DynRangeRespPacket *rxrangeresp;
        inline static DynTagRangePacket rangemsg;
        inline static uint64_t txTime;
        inline static uint8_t rxstatus;
        inline static uint8_t receiver;
        inline static bool rxExpected = false;
    };

    void handleRx(uint8_t rxstatus)
    {
        syncDbBufferToStatus(rxstatus);
        /* Clear good RX frame event in the DW IC status register. */
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
        uint32_t frame_len = readDbRxFrameLen();

        if (RangeSlot::rxExpected && frame_len == sizeof(DynRangeRespPacket) + DWT_FRAME_CRC_LEN)
        {
            RangeSlot::rxExpected = false;
            dwt_readrxdata(rx_buffer, frame_len, 0);
            RangeSlot::rxrangeresp = (DynRangeRespPacket *)rx_buffer;

            if (RangeSlot::rxrangeresp->receiver == config.address && RangeSlot::rxrangeresp->sender == RangeSlot::receiver)
            {
                uint32_t poll_tx_ts, resp_rx_ts;
                uint32_t uint_rtd_resp;
                int32_t rtd_init, rtd_resp;
                float clockOffsetRatio;

                /* Retrieve poll transmission and response reception timestamps. */
                poll_tx_ts = dwt_readtxtimestamplo32();
                uint32_t rxsystime;
                readDbRxTimestamps(resp_rx_ts, rxsystime);

                /* Read carrier integrator value and calculate clock offset ratio. */
                clockOffsetRatio = ((float)dwt_readclockoffset()) / (uint32_t)(1 << 26);

                /* Get timestamps embedded in response message. */
                uint_rtd_resp = RangeSlot::rxrangeresp->resp_delay;
                rtd_init = resp_rx_ts - poll_tx_ts;

                sync_meshtime(RangeSlot::txTime + RangeSlot::rxrangeresp->synctime_delta, RangeSlot::txTime - ts_sync_base);

                // Keep active anchor marked as recently heard
                if (RangeSlot::rxrangeresp->sender >= 0xA1 && RangeSlot::rxrangeresp->sender < 0xA1 + DynMac::n_anchors)
                {
                    anchorinfos[RangeSlot::rxrangeresp->sender - 0xA1].lastRX = ts_sync_base + rxsystime;
                }

                /* Compute time of flight and distance, using clock offset ratio. */
                rtd_resp = uint_rtd_resp;
                tof = ((rtd_init - rtd_resp * (1 - clockOffsetRatio)) / 2.0) * DWT_TIME_UNITS;
                distance = tof * SPEED_OF_LIGHT;
                distances[target_tag_ix].distances[distances[target_tag_ix].size % DISTBUFSIZE] = distance;
                distances[target_tag_ix].size++;
                distances[target_tag_ix].timestamp = (ts_sync_base + rxsystime) / MS_TO_DWT_TIME;
                distances[target_tag_ix].consumed = false;

                if (UWB_DEBUG)
                {
                    Serial.print("[RNG] sf=");
                    Serial.print((uint32_t)superframe_seq);
                    Serial.print(" sl=");
                    Serial.print(nextslot);
                    Serial.print(" A");
                    Serial.print(RangeSlot::receiver - 0xA0);
                    Serial.print(": ");
                    Serial.print((long)(distance * 100.0));
                    Serial.println(" cm");
                }

                if (!workingReceive)
                {
                    workingReceive = true;
                    // enable all leds
                    dwt_write32bitreg(GPIO_MODE_ID, (0b001 << 18) | (0b001 << 15) | (0b001 << 12) | (0b001 << 9) | (0b001 << 6) | (0b001 << 3) | (0b001 << 0));
                }
            }
            else
            {
                Serial.print("[RX]  mismatch from=0x");
                Serial.print(RangeSlot::rxrangeresp->sender, HEX);
                Serial.print(" to=0x");
                Serial.print(RangeSlot::rxrangeresp->receiver, HEX);
                Serial.print(" (exp=0x");
                Serial.print(RangeSlot::receiver, HEX);
                Serial.println(")");
            }
        }
        else if (frame_len == sizeof(BeaconPacket) + DWT_FRAME_CRC_LEN)
        {
            dwt_readrxdata(rx_buffer, frame_len, 0);
            rxbeacon = (BeaconPacket *)&rx_buffer;

            uint32_t rxlo32, rxsystime;
            readDbRxTimestamps(rxlo32, rxsystime);
            uint64_t rx_synctime = ts_sync_base + rxsystime;

            if (rxbeacon->sender >= 0xA1 && rxbeacon->sender < 0xA1 + DynMac::n_anchors)
            {
                anchorinfos[rxbeacon->sender - 0xA1].lastRX = rx_synctime;
                sync_meshtime(rxbeacon->synctime, rxsystime);
                if (!synced)
                {
                    synced = true;
                    Serial.print("[SYNC] tag synced via BCN A");
                    Serial.println(rxbeacon->sender - 0xA0);
                }
                Serial.print("[BCN] A");
                Serial.print(rxbeacon->sender - 0xA0);
                Serial.print(" @");
                Serial.print((uint32_t)(rx_synctime / MS_TO_DWT_TIME));
                Serial.println("ms");
            }
            else
            {
                Serial.print("[BCN] invalid sender=0x");
                Serial.println(rxbeacon->sender, HEX);
            }
        }
        else
        {
            Serial.print("[RX]  unexpected len=");
            Serial.println(frame_len);
        }
        releaseDbRxBuffer();
    }

    uint8_t selectNextAnchor()
    {
        for (uint8_t offset = 1; offset <= DynMac::n_anchors; offset++)
        {
            uint8_t ind = (lastAnchorIndex + offset) % DynMac::n_anchors;
            uint64_t last_rx = anchorinfos[ind].lastRX;
            if (last_rx == 0 || synctime < last_rx)
                continue;
            uint64_t age_ms = (synctime - last_rx) / MS_TO_DWT_TIME;
            if (age_ms < 20 * 1000)
                return ind;
        }
        // Fallback: no anchor recently heard, round-robin through all anchors to discover
        return (lastAnchorIndex + 1) % DynMac::n_anchors;
    }

    void rangeSlot()
    {
        // Response arrives ~2.9ms after poll TX; 5ms timeout fits cleanly inside the 8ms slot.
        dwt_setrxtimeout(5000);

        dwt_forcetrxoff(); // turn off TX/RX
        // Drain any unread double-buffer frame from beacon_listen() before ranging so it isn't mistaken for a RangeResp
        uint8_t pending_rx;
        while (hasActiveRxFrame(pending_rx = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0)))
        {
            syncDbBufferToStatus(pending_rx);
            releaseDbRxBuffer();
        }
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK | SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR); // reset status

        RangeSlot::txTime = (superframe_seq * DynMac::superframe_duration_ticks) + (nextslot * DynMac::slot_duration_ticks);
        if (RangeSlot::txTime <= synctime || RangeSlot::txTime - synctime < MS_TO_DWT_TIME / 2)
        {
            Serial.print("[SLOT] sl=");
            Serial.print(nextslot);
            Serial.println(" too close, skip");
            return;
        }

        // Choose target anchor BEFORE building and sending the poll frame
        lastAnchorIndex = selectNextAnchor();
        RangeSlot::receiver = 0xA1 + lastAnchorIndex;
        RangeSlot::rangemsg.receiver = RangeSlot::receiver;
        RangeSlot::rangemsg.synctime = RangeSlot::txTime;

        if (RangeSlot::txTime - ts_sync_base <= UINT32_MAX)
            dwt_setdelayedtrxtime(RangeSlot::txTime - ts_sync_base);
        else
        {
            dwt_setdelayedtrxtime(RangeSlot::txTime - ts_sync_base - (1ULL << 32));
        }

        dwt_writetxdata(sizeof(RangeSlot::rangemsg), (uint8_t *)&RangeSlot::rangemsg, 0); /* Zero offset in TX buffer. */
        dwt_writetxfctrl(sizeof(RangeSlot::rangemsg) + DWT_FRAME_CRC_LEN, 0, 1);
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
        int ret = dwt_starttx(DWT_START_TX_DELAYED | DWT_RESPONSE_EXPECTED);

        if (ret != 0)
        {
            Serial.print("[TX]  sf=");
            Serial.print((uint32_t)superframe_seq);
            Serial.print(" sl=");
            Serial.print(nextslot);
            Serial.print(" A");
            Serial.print(RangeSlot::receiver - 0xA0);
            Serial.print(" FAIL ret=");
            Serial.print(ret);
            Serial.print(" sys=0x");
            Serial.println(dwt_read32bitreg(SYS_STATUS_ID), HEX);
            return;
        }

        /* Poll DW IC until TX frame sent event set. */
        while (!(status_reg = dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
        {
        };

        RangeSlot::rxExpected = true;

        /* Poll for reception of response frame or error/timeout. */
        do
        {
            RangeSlot::rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);
            status_reg = dwt_read32bitreg(SYS_STATUS_ID);
        } while (!hasActiveRxFrame(RangeSlot::rxstatus) &&
                 !(status_reg & (SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR)));

        if (hasActiveRxFrame(RangeSlot::rxstatus))
        {
            rxState = RXState::RangeSlot;
            handleRx(RangeSlot::rxstatus);
        }
        else
        {
            uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);
            Serial.print("[RNG] sf=");
            Serial.print((uint32_t)superframe_seq);
            Serial.print(" sl=");
            Serial.print(nextslot);
            Serial.print(" A");
            Serial.print(RangeSlot::receiver - 0xA0);
            Serial.print((status_reg & SYS_STATUS_ALL_RX_TO) ? ": TIMEOUT" : ": RX_ERR");
            Serial.print(" (sys=0x");
            Serial.print(status_reg, HEX);
            Serial.print(" rdb=0x");
            Serial.print(rxstatus, HEX);
            Serial.println(")");
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR);
        }
        RangeSlot::rxExpected = false;
    }

    void beacon_listen()
    {
        dwt_setrxtimeout(10 * 1000);

        if (!is_rx_active())
        {
            dwt_forcetrxoff();
            dwt_rxenable(DWT_START_RX_IMMEDIATE);
        }
        status_reg = dwt_read32bitreg(SYS_STATUS_ID);
        uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);

        if (hasActiveRxFrame(rxstatus))
        {
            rxState = RXState::BeaconListen;
            handleRx(rxstatus);
        }
        else if (status_reg & SYS_STATUS_RXFTO_BIT_MASK)
        {
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFTO_BIT_MASK);
        }
        else if (status_reg & SYS_STATUS_ALL_RX_ERR)
        {
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_ERR);
        }
    }
};
