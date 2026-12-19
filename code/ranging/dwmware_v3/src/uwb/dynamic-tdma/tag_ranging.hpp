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

#include "uwb/ranging_types.hpp"
#include "util/static_map.hpp"
#include "uwb/dynamic-tdma/config.hpp"

inline constexpr size_t tag_count = N_TAGS;

constexpr ct::Entry<uint64_t, uint8_t> entries[] = {
    {0xEDA70CC27E5, 0xB1},
    {0x36EED12781C5, 0xB2},
    {0x45D43AA59735, 0xB3},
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

    bool mySlots[DynMac::n_slots / 8 + 1];
    uint64_t synctime;
    uint64_t superframe_seq;
    uint32_t nextslot;
    uint8_t lastAnchorIndex = 0; // last index in anchorinfos ranged to
    bool db_buf1 = false;        // tracks active DW3000 double-buffer index (starts at buffer 0)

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

        for (int i = 0; i < sizeof(mySlots) / sizeof(bool); i++)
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
            UWB_Common::config.address = 0xA0 + ANCHOR_ID;
        }
        else
        {
            UWB_Common::config.address = *addresslookup;
        }
        Serial.print("set uwb address: ");
        Serial.println(UWB_Common::config.address, HEX);

        uint32_t mySlot = (UWB_Common::config.address - 0xA0) - 1;
        mySlotOffsetMS = mySlot * anchorConfig.slotOffsetMS;
        RangeSlot::rangemsg.sender = UWB_Common::config.address; // set sender
        tx_marker_msg[0] = UWB_Common::config.address;

        mySlots[config.address - 0xB0] = 0xFF; // placeholder

        for (int i = 0; i < DynMac::n_anchors; i++)
        {
            anchorinfos[i].lastRX = 0;
        }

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
        dwt_write32bitreg(SYS_TIME_ID, 0);
        synctime = ts_sync_base + (uint64_t)systime;
        superframe_seq = synctime / DynMac::superframe_duration_ticks;

        nextslot = (uint32_t)(synctime - (superframe_seq * DynMac::superframe_duration_ticks)) / DynMac::slot_duration_ticks + 1;

        if (nextslot == 0)
            beacon_listen();
        else if (isMySlot(nextslot))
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
    };

    void handleRx(uint8_t rxstatus)
    {
        if (rxState = RXState::RangeSlot)
        {
            syncDbBufferToStatus(rxstatus);
            /* Clear good RX frame event in the DW IC status register. */
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
            uint32_t frame_len = readDbRxFrameLen();
            if (rxState == RXState::RangeSlot && frame_len == sizeof(DynRangeRespPacket) + DWT_FRAME_CRC_LEN)
            {
                dwt_readrxdata(rx_buffer, frame_len, 0);
                RangeSlot::rxrangeresp = (DynRangeRespPacket *)rx_buffer;

                if (RangeSlot::rxrangeresp->receiver == config.address && RangeSlot::rxrangeresp->sender == RangeSlot::receiver)
                {
                    uint32_t poll_tx_ts, resp_rx_ts, poll_rx_ts, resp_tx_ts;
                    uint32_t uint_rtd_resp;
                    int32_t rtd_init, rtd_resp;
                    float clockOffsetRatio;

                    /* Retrieve poll transmission and response reception timestamps. See NOTE 9 below. */
                    poll_tx_ts = dwt_readtxtimestamplo32();
                    uint32_t rxsystime;
                    readDbRxTimestamps(resp_rx_ts, rxsystime);

                    /* Read carrier integrator value and calculate clock offset ratio. See NOTE 11 below. */
                    clockOffsetRatio = ((float)dwt_readclockoffset()) / (uint32_t)(1 << 26);

                    uint64_t rxms = millis();

                    /* Get timestamps embedded in response message. */
                    uint_rtd_resp = RangeSlot::rxrangeresp->resp_delay;
                    uint32_t resp_systs;

                    rtd_init = resp_rx_ts - poll_tx_ts;
                    uint64_t resptime_us = (rtd_init >> 8) / UUS_TO_DWT_TIME;
                    PRINTVAR((uint32_t)resptime_us);
                    PRINTVAR(RangeSlot::rxrangeresp->resp_delay >> 8);

                    sync_meshtime(RangeSlot::txTime + RangeSlot::rxrangeresp->synctime_delta, RangeSlot::txTime);

                    /* Compute time of flight and distance, using clock offset ratio to correct for differing local and remote clock rates */
                    rtd_resp = uint_rtd_resp;

                    tof = ((rtd_init - rtd_resp * (1 - clockOffsetRatio)) / 2.0) * DWT_TIME_UNITS;
                    PRINTVAR(clockOffsetRatio * 1e6);
                    PRINTVAR(tof * 1e9);
                    PRINTVAR(tof * SPEED_OF_LIGHT);
                    PRINTVAR(rtd_init * DWT_TIME_UNITS * 1e9);
                    PRINTVAR(rtd_resp * DWT_TIME_UNITS * 1e9);
                    PRINTVAR(((rtd_init - rtd_resp) / 2) * DWT_TIME_UNITS * 1e9);
                    distance = tof * SPEED_OF_LIGHT;
                    distances[target_tag_ix].distances[distances[target_tag_ix].size % DISTBUFSIZE] = distance;
                    distances[target_tag_ix].size++;
                    distances[target_tag_ix].timestamp = (ts_sync_base + rxsystime) / MS_TO_DWT_TIME;
                    distances[target_tag_ix].consumed = false;

                    // IMPORTANT: THIS IS DISABLED TO MAKE RANGING FASTER
                    if (true || UWB_DEBUG)
                    {
                        Serial.print("= ");
                        Serial.print(target_tag_ix);
                        Serial.print(" ");
                        Serial.print((long)(distance * 100.0));
                        Serial.print(" ");
                        Serial.println(millis());
                    }

                    if (!workingReceive)
                    {
                        workingReceive = true;
                        // enable all leds
                        dwt_write32bitreg(GPIO_MODE_ID, (0b001 << 18) | (0b001 << 15) | (0b001 << 12) | (0b001 << 9) | (0b001 << 6) | (0b001 << 3) | (0b001 << 0));
                    }
                    Serial.print(".");
                }
                else
                {
                    Serial.print("NM ");
                }
            }
            else if (frame_len == sizeof(BeaconPacket) + DWT_FRAME_CRC_LEN)
            {
                dwt_readrxdata(rx_buffer, frame_len, 0);
                rxbeacon = (BeaconPacket *)&rx_buffer;

                uint32_t rxlo32, rxsystime;
                readDbRxTimestamps(rxlo32, rxsystime);
                dwt_write32bitreg(SYS_TIME_ID, 0);
                uint64_t synctime = ts_sync_base + rxsystime;

                anchorinfos[rxbeacon->sender - 0xA1].lastRX = synctime;
                sync_meshtime(rxbeacon->synctime, rxsystime);

                PRINTVARHEX(rxbeacon->sender);
            }
            else
            {
                Serial.println("FLNOK ");
            }
            releaseDbRxBuffer();
        }
        
    }

    void rangeSlot()
    {

        dwt_setrxtimeout(80 * 1000);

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
        if (RangeSlot::txTime - synctime < DynMac::slot_duration_ticks / 20)
        {
            Serial.print("Slot Timeout: ");
            PRINTVAR((uint32_t)(RangeSlot::txTime - synctime));
        }

        if (RangeSlot::txTime - ts_sync_base <= UINT32_MAX)
            dwt_setdelayedtrxtime(RangeSlot::txTime - ts_sync_base);
        else
        {
            dwt_setdelayedtrxtime(RangeSlot::txTime - ts_sync_base - (1ULL << 32));
            Serial.println("NRTX");
        }

        // PRINTVARHEX(rangemsg.receiver);
        RangeSlot::rangemsg.synctime = RangeSlot::txTime;
        dwt_writetxdata(sizeof(RangeSlot::rangemsg), (uint8_t *)&RangeSlot::rangemsg, 0); /* Zero offset in TX buffer. */
        dwt_writetxfctrl(sizeof(RangeSlot::rangemsg) + DWT_FRAME_CRC_LEN, 0, 1);
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
        int ret = dwt_starttx(DWT_START_TX_DELAYED | DWT_RESPONSE_EXPECTED);

        uint8_t anchorToRange = lastAnchorIndex + 1;
        if (anchorToRange >= DynMac::n_anchors)
            anchorToRange = 0;
        while ((anchorToRange % DynMac::n_anchors) != lastAnchorIndex)
        {
            uint8_t addr = 0xA1 + (anchorToRange % DynMac::n_anchors);
            uint64_t timesince = synctime - anchorinfos[addr - 0xA1].lastRX;
            uint32_t ts32ms = (uint32_t)(timesince / MS_TO_DWT_TIME);
            if (timesince < 5 * 1000 * MS_TO_DWT_TIME)
            {
                break;
            }
            anchorToRange += 1;
        }

        lastAnchorIndex = anchorToRange % DynMac::n_anchors;
        RangeSlot::receiver = RangeSlot::rangemsg.receiver;
        RangeSlot::rangemsg.receiver = 0xA1 + lastAnchorIndex;

        if (ret != 0)
        {
            Serial.print("Range SEND FAILED, send result =");
            Serial.println(ret);
            status_reg = dwt_read32bitreg(SYS_STATUS_ID);
            PRINTVARHEX(status_reg);
            delay(100);
            return;
        }
        Serial.print(". ");
        /* Poll DW IC until TX frame sent event set. See NOTE 6 below. */
        while (!(status_reg = dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
        {
        };

        /* We assume that the transmission is achieved correctly, poll for reception of a frame or error/timeout. See NOTE 8 below. */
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
        }else
        {
            Serial.print(">SRRX error: ");
            Serial.print(status_reg, HEX);
            uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);
            PRINTVARHEX(rxstatus);
        }

        
    }

    void beacon_listen()
    {
        uint32_t frame_len;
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
            handleRx(rxstatus);
        }
        else if (status_reg & SYS_STATUS_RXFTO_BIT_MASK)
        {
        }
        else if (status_reg & SYS_STATUS_ALL_RX_ERR)
        {
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_ERR);
        }
    }
};
