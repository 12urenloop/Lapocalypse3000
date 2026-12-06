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

AnchorPacket txmsg;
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
    unsigned short target_tag_ix;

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
    }

    void setup()
    {
        UWB_Common::setup();

        /* Set expected response's delay and timeout. See NOTE 1 and 5 below.
         * As this example only handles one incoming frame with always the same delay and timeout, those values can be set here once for all. */
        dwt_setrxaftertxdelay(POLL_TX_TO_RESP_RX_DLY_UUS);
        dwt_setrxtimeout(RESP_RX_TIMEOUT_UUS);

        dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO);

        unsigned int rx_timeout = 7000;
        dwt_write32bitreg(RX_FWTO_ID, rx_timeout);
        txmsg.msgtype = RangeInit;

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
        txmsg.sender = UWB_Common::config.address; // set sender
        tx_marker_msg[0] = UWB_Common::config.address;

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
        beacon_listen();
        delay(1);
    }

    bool is_rx_active()
    {
        uint32_t state = dwt_read32bitreg(SYS_STATE_LO_ID);

        uint8_t rx_state = (state >> 8) & 0x0F;

        return rx_state != 0x00;
    }

    void beacon_listen()
    {
        uint32_t frame_len;
        unsigned long startms = millis();
        long iters = 0;

        if (!is_rx_active()){
            dwt_forcetrxoff();
            dwt_rxenable(DWT_START_RX_IMMEDIATE);
        }
        status_reg = dwt_read32bitreg(SYS_STATUS_ID);
        uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);

        if ((rxstatus & RDB_STATUS_RXFCG0_BIT_MASK) || (rxstatus & RDB_STATUS_RXFCG1_BIT_MASK))
        {
            /* Clear good RX frame event in the DW IC status register. */
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);

            /* A frame has been received, read it into the local buffer. */
            frame_len = dwt_read32bitreg(RX_FINFO_ID) & RXFLEN_MASK;
            if (frame_len == sizeof(BeaconPacket) + DWT_FRAME_CRC_LEN)
            {
                dwt_readrxdata(rx_buffer, frame_len, 0);
                rxbeacon = (BeaconPacket *)&rx_buffer;

                uint32_t systime = dwt_readsystimestamphi32();
                dwt_write32bitreg(SYS_TIME_ID, 0);
                uint64_t synctime = ts_sync_base + systime;

                anchorinfos[rxbeacon->sender - 0xA0 - 1].lastRX = synctime;

                PRINTVARHEX(rxbeacon->sender);
            }
            
            if(rxstatus & RDB_STATUS_RXFCG0_BIT_MASK) dwt_write8bitoffsetreg(
            RDB_STATUS_ID, 0, RDB_STATUS_CLEAR_BUFF0_EVENTS);
            else if(rxstatus & RDB_STATUS_RXFCG1_BIT_MASK) dwt_write8bitoffsetreg(
            RDB_STATUS_ID, 0, RDB_STATUS_CLEAR_BUFF1_EVENTS);

            dwt_signal_rx_buff_free();
        }
        else if (status_reg & SYS_STATUS_RXFTO_BIT_MASK)
        {
        }
        else if(status_reg != 0)
        {
            Serial.println("RX error");
            Serial.println(status_reg, HEX);
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_ERR);
        }
    }
};
