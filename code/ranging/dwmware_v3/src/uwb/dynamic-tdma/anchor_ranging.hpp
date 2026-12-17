#pragma once
#include "uwb/UWB_common.hpp"
#include "env/tagconfig.hpp"
#include "uwb/dynamic-tdma/config.hpp"

#ifndef TAG_ID
#define TAG_ID 1
#endif

#define RESP_RX_TIMEOUT_UUS 400
#define POLL_RX_TO_RESP_TX_DLY_UUS 8

#define TARGET_XTAL_OFFSET_VALUE_PPM_MIN (2.0f)
#define TARGET_XTAL_OFFSET_VALUE_PPM_MAX (4.0f)

/* The FS_XTALT_MAX_VAL defined the maximum value of the trimming value */
#define FS_XTALT_MAX_VAL (XTAL_TRIM_BIT_MASK)

/* The typical trimming range (with 4.7pF external caps is ~77ppm (-65ppm to +12ppm) over all steps, see DW3000 Datasheet */
#define AVG_TRIM_PER_PPM ((FS_XTALT_MAX_VAL + 1) / 77.0f)
#include <Arduino.h>
#include "util/device_address.hpp"

#include "util/static_map.hpp"


/* Frames used in the ranging process. See NOTE 3 below. */
// layout: sender, receiver, message code, seq number 2 bytes.
// static uint8_t rx_poll_msg[] = {0x01, 0xA0 + TAG_ID, 0xE0, 0, 0};
// layout: sender, receiver, message code, response delay 4 bytes, seq number 2 bytes, sync timestamp 4 bytes.
// static uint8_t tx_resp_msg[] = {0xA0 + TAG_ID, 0x01, 0xE1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
// static uint8_t uCurrentTrim_val;



#ifndef XTALTRIM
#define XTALTRIM 26
#endif


constexpr ct::Entry<uint64_t, uint8_t> entries[] = {
    {0xCCDCC5D8CBB0, 0xA1},
    {0x4879C7D8CBB0, 0xA2},
    {0xF404916CDDA0, 0xA3},
    {0x8FFDB7EDC0C, 0xA4},
    {0xD474BA6D9FE8, 0xA5},
    {0xC8ACD6513E38, 0xA6},
    {0x94F9D3A172E0, 0xA7}
};


inline constexpr auto idmap = ct::make_static_map(entries);

DynTagRangePacket* rxtagrangemsg;

BeaconPacket beaconmsg;
DynRangeRespPacket rangerespmsg;
class SSTWR_Responder : UWB_Common
{
public:
    
    uint32_t status_reg;
    uint32_t lastReceive;
    bool workingReceive;

    /* Timestamps of frames transmission/reception. */
    uint64_t poll_rx_ts;
    uint64_t resp_tx_ts;
    float trim_calc_val, offset_ppm_calc_val;

    


    SSTWR_Responder(UWB_Common::Config cconfig){
        UWB_Common::config = cconfig;
    }


    void setup()
    {
        UWB_Common::setup();

        // enable all leds
        dwt_write32bitreg(GPIO_MODE_ID, (0b001 << 18) | (0b001 << 15) | (0b001 << 12) | (0b001 << 9) | (0b001 << 6) | (0b001 << 3) | (0b001 << 0));
        
        /* Read the initial crystal trimming value. This needs to be done after dwt_initialise(), which sets up initial trimming code.*/
        // dwt_setxtaltrim(XTALTRIM);
        // uCurrentTrim_val = dwt_getxtaltrim();
        // trim_calc_val = (TARGET_XTAL_OFFSET_VALUE_PPM_MAX + TARGET_XTAL_OFFSET_VALUE_PPM_MIN) / 2;
        // offset_ppm_calc_val = CLOCK_OFFSET_PPM_TO_RATIO * 1e6;

        beaconmsg.msgtype = RangeResp;

        auto addresslookup = idmap.find(getDeviceAddress());
        if(addresslookup == nullptr){
            Serial.println("could not find address for MAC ");
            // Serial.println(getDeviceAddress(), HEX);
            delay(10000);
            //this just crashes the firmware for now
        }
        config.address = *addresslookup;
        beaconmsg.sender = config.address;
        Serial.print("set address to ");
        Serial.println(beaconmsg.sender, HEX);

        beaconmsg.sender = config.address;
        rangerespmsg.sender = config.address;
        rangerespmsg.msgtype = RangeResp;
    }

    void loop(){
        common_loop();
        SSTWR_respond();
        send_beacon();
    }

    void send_beacon(){
        dwt_forcetrxoff(); // turn off RX before sending beacon
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK); // reset status
        uint32_t systime = dwt_readsystimestamphi32();
        dwt_write32bitreg(SYS_TIME_ID, 0);
        uint64_t synctime = ts_sync_base + systime;
        
        uint64_t superframe_seq = synctime / DynMac::superframe_duration_ticks;
        if(superframe_seq % DynMac::n_anchors != (config.address - 0xA0 - 1)) return; // it's not our time to send a beacon

        uint64_t nextBeaconTxTime = (superframe_seq + 1) * DynMac::superframe_duration_ticks;
        
        if(nextBeaconTxTime - synctime > 15 * DynMac::slot_duration_ticks) //too soon to prepare beacon send already, listen meanwhile
        {
            // Serial.print("BSOON: ");
            // PRINTVAR(systime / MS_TO_DWT_TIME);
            // PRINTVAR(ts_sync_base / MS_TO_DWT_TIME);
            // PRINTVAR(synctime / MS_TO_DWT_TIME);
            // PRINTVAR(superframe_seq);
            // PRINTVAR(nextBeaconTxTime / MS_TO_DWT_TIME);
            // PRINTVAR((nextBeaconTxTime - synctime) / MS_TO_DWT_TIME);
            return;
        }
        beaconmsg.synctime = nextBeaconTxTime;
        dwt_writetxdata(sizeof(beaconmsg), (uint8_t*)&beaconmsg, 0);   /* Zero offset in TX buffer. */
        dwt_writetxfctrl(sizeof(beaconmsg) + DWT_FRAME_CRC_LEN, 0, 1); 
        if (nextBeaconTxTime < synctime + MS_TO_DWT_TIME * 2) return; //past deadline

        //schedule send, taking possible rollover into account
        if(nextBeaconTxTime - ts_sync_base <= UINT32_MAX)
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base);
        else{
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base - (1ULL << 32));
            Serial.println("NRTX");
        }

        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
        int ret = dwt_starttx(DWT_START_TX_DELAYED);
        Serial.print("B ");

        if (ret != 0)
        {
            Serial.print("Beacon SEND FAILED, send result =");
            Serial.println(ret);
            delay(100);
            return;
        }

        /* Poll DW IC until TX frame sent event set. See NOTE 6 below. */
        while (!(status_reg = dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
        {
        };
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);

    }

    void SSTWR_respond(){
        /* Activate reception immediately. */
        uint32_t frame_len;
        int ret;
        long iters = 0;
        uint32_t resp_tx_time;
        unsigned long startms = millis();

        dwt_setrxtimeout(9 * 1000);
        
        /* Poll for reception of a frame or error/timeout. See NOTE 6 below. */
        dwt_rxenable(DWT_START_RX_IMMEDIATE);
        while (!((status_reg = dwt_read32bitreg(SYS_STATUS_ID)) & (SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_ERR | SYS_STATUS_RXFTO_BIT_MASK)))
        { 
            if(iters % 1000 == 0 && millis() - startms >= 1000){
                Serial.println("spinlock timeout");
                break;
            }
            iters ++;
        };

        if (status_reg & SYS_STATUS_RXFCG_BIT_MASK)
        {

            /* Clear good RX frame event in the DW IC status register. */
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
            // UART_puts("RECV\r\n");

            /* A frame has been received, read it into the local buffer. */
            frame_len = dwt_read32bitreg(RX_FINFO_ID) & RXFLEN_MASK;
            if (frame_len == sizeof(DynTagRangePacket) + DWT_FRAME_CRC_LEN)
            {
                // UART_puts("READ\r\n");
                dwt_readrxdata(rx_buffer, frame_len, 0);
                rxtagrangemsg = (DynTagRangePacket*)&rx_buffer;

                /* Check that the frame is a poll sent by "SS TWR initiator" example.
                 * As the sequence number field of the frame is not relevant, it is cleared to simplify the validation of the frame. */
                if (rxtagrangemsg->receiver == config.address) // if destination is our address
                {
                    // UART_puts("CHECK\r\n");


                    /* Retrieve poll reception timestamp. */
                    poll_rx_ts = get_rx_timestamp_u64();

                    /* Compute response message transmission time. See NOTE 7 below. */
                    resp_tx_time = ((poll_rx_ts >> 8) + (POLL_RX_TO_RESP_TX_DLY_UUS  * UUS_TO_DWT_TIME)); // (poll_rx_ts + (POLL_RX_TO_RESP_TX_DLY_UUS * UUS_TO_DWT_TIME)) >> 8;
                    dwt_setdelayedtrxtime(resp_tx_time);

                    /* Response TX timestamp is the transmission time we programmed plus the antenna delay. */
                    resp_tx_ts = (((uint64_t)(resp_tx_time & 0xFFFFFFFEUL)) << 8) + TX_ANT_DLY;

                    
                    uint64_t resptime = resp_tx_ts - poll_rx_ts;
                    
                    /* Write all timestamps in the final message. See NOTE 8 below. */
                    // resp_msg_set_ts(&tx_resp_msg[RESP_MSG_POLL_RX_TS_IDX], poll_rx_ts);
                    // resp_msg_set_ts(&tx_resp_msg[RESP_MSG_RESP_TX_TS_IDX], resp_tx_ts);
                    rangerespmsg.resp_delay = (uint32_t)resptime;
                    
                    uint32_t rxsystime = dwt_readrxtimestamphi32();
                    if(rxtagrangemsg->synctime < ts_sync_base + rxsystime){
                        rangerespmsg.synctime_delta = (ts_sync_base + rxsystime) - rxtagrangemsg->synctime;
                    }else{
                        rangerespmsg.synctime_delta = 0;
                    }
                    // resp_msg_set_ts(&tx_resp_msg[RESP_SYSTS_IDX], (uint32_t)0xF0F0);
                    
                    /* Write and send the response message. See NOTE 9 below. */
                    // tx_resp_msg[ALL_MSG_SN_IDX] = frame_seq_nb;
                    rangerespmsg.receiver = rxtagrangemsg->sender;  // receiver is the sender of the received packet
                    // write_tx_frame(&beaconmsg, sizeof(beaconmsg));
                    dwt_writetxdata(sizeof(rangerespmsg), (uint8_t*)&rangerespmsg, 0);   /* Zero offset in TX buffer. */
                    dwt_writetxfctrl(sizeof(rangerespmsg) + DWT_FRAME_CRC_LEN, 0, 1);            /* Zero offset in TX buffer, ranging. */
                    
                    ret = dwt_starttx(DWT_START_TX_DELAYED | DWT_RESPONSE_EXPECTED);
                    PRINTVAR(rangerespmsg.resp_delay >> 8);
                    // Serial.print("B ");
                    // Serial.print((uint32_t)(ts_sync_base >> 32), HEX);
                    // Serial.print((uint32_t)ts_sync_base, HEX);

                    // Serial.print(" S ");
                    // Serial.print(resp_tx_time, HEX);

                    // Serial.print(" | ");

                    // Serial.print((uint32_t)(beaconmsg.synctime >> 32), HEX);
                    // Serial.print((uint32_t)(beaconmsg.synctime), HEX);
                    // Serial.println();

                    /* If dwt_starttx() returns an error, abandon this ranging exchange and proceed to the next one. See NOTE 10 below. */
                    if (ret == DWT_SUCCESS)
                    {
                        // UART_puts("SENT\r\n");
                        /* Poll DW IC until TX frame sent event set. See NOTE 6 below. */
                        while (!(dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
                        { };
                        
                        /* Clear TXFRS event. */
                        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
                        
                        /* Increment frame sequence number after transmission of the poll message (modulo 256). */
                        frame_seq_nb++;
                    }else{
                        dwt_writefastCMD(CMD_TXRXOFF);

                        Serial.print("TX FAILED: "); Serial.println(ret);
                        Serial.print("SYS: "); Serial.println(dwt_read32bitreg(SYS_STATE_LO_ID), HEX);
                        uint16_t checkTxOK = dwt_read8bitoffsetreg(SYS_STATUS_ID, 3); // Read at offset 3 to get the upper 2 bytes out of 5
                        Serial.print("ID3: "); Serial.println(checkTxOK, HEX);
                        Serial.print("TXOK: "); Serial.println((checkTxOK & (SYS_STATUS_HPDWARN_BIT_MASK>>24)), HEX);
                    }

                    //syncing
                    sync_meshtime(rxtagrangemsg->synctime, rxsystime);
                    Serial.print(". ");
                    

                }else{
                    // Serial.print(">no match, from: ");
                    // Serial.print(rxmsg->receiver);
                    // Serial.print(", type: ");
                    // Serial.print(rxmsg->msgtype);
                    // Serial.print("rx_buffer: ");
                    // for (int i = 0; i < frame_len; i++) {
                    //     Serial.print(rx_buffer[i], HEX);
                    //     Serial.print(" ");
                    // }
                    // Serial.print("comparing to "); Serial.println(config.address, HEX);
                    // Serial.println();
                    Serial.print(">NM: ");
                    Serial.println(rxtagrangemsg->receiver, HEX);
                }
            }else{
                Serial.print("FLNOK: ");
                Serial.println(frame_len);
            }
        }
        else if(status_reg & SYS_STATUS_RXFTO_BIT_MASK){
            // Serial.println();
            // Serial.println("TO");
        }
        else
        {
            Serial.println("RX error");
            Serial.println(status_reg, HEX);
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_ERR);
        }
    }
};
