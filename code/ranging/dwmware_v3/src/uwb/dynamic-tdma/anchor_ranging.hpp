#pragma once
#include "uwb/UWB_common.hpp"
#include "env/tagconfig.hpp"
#include "uwb/dynamic-tdma/config.hpp"

#ifndef TAG_ID
#define TAG_ID 1
#endif

#define RESP_RX_TIMEOUT_UUS 400
#define POLL_RX_TO_RESP_TX_DLY_UUS 1650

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

    /* Initial sync state */
    bool synced = false;
    bool send_initial_beacon = false;
    bool db_buf1 = false; // tracks active DW3000 double-buffer index (starts at buffer 0)
    uint32_t boot_ms = 0;
    uint32_t sync_wait_ms = 0;

    


    SSTWR_Responder(UWB_Common::Config cconfig){
        UWB_Common::config = cconfig;
    }


    void setup()
    {
        UWB_Common::setup();

        dwt_setdblrxbuffmode(DBL_BUF_STATE_EN, DBL_BUF_MODE_AUTO);
        dwt_configciadiag(DW_CIA_DIAG_LOG_MIN | DW_CIA_DIAG_LOG_ALL);
        db_buf1 = false;

        // enable all leds
        dwt_write32bitreg(GPIO_MODE_ID, (0b001 << 18) | (0b001 << 15) | (0b001 << 12) | (0b001 << 9) | (0b001 << 6) | (0b001 << 3) | (0b001 << 0));
        
        /* Read the initial crystal trimming value. This needs to be done after dwt_initialise(), which sets up initial trimming code.*/
        // dwt_setxtaltrim(XTALTRIM);
        // uCurrentTrim_val = dwt_getxtaltrim();
        // trim_calc_val = (TARGET_XTAL_OFFSET_VALUE_PPM_MAX + TARGET_XTAL_OFFSET_VALUE_PPM_MIN) / 2;
        // offset_ppm_calc_val = CLOCK_OFFSET_PPM_TO_RATIO * 1e6;

        beaconmsg.msgtype = Beacon;

        auto addresslookup = idmap.find(getDeviceAddress());
        if(addresslookup == nullptr){
            Serial.println("[INIT] ERROR: could not find address for MAC");
            delay(10000);
            //this just crashes the firmware for now
        }
        config.address = *addresslookup;
        beaconmsg.sender = config.address;
        Serial.print("[INIT] anchor address=0x");
        Serial.println(beaconmsg.sender, HEX);

        beaconmsg.sender = config.address;
        rangerespmsg.sender = config.address;
        rangerespmsg.msgtype = RangeResp;

        synced = false;
        send_initial_beacon = false;
        boot_ms = millis();
        sync_wait_ms = DynMac::anchor_sync_wait_base_ms +
                       (uint32_t)(config.address - 0xA1) * DynMac::anchor_sync_wait_step_ms;
        Serial.print("[SYNC] anchor waiting ");
        Serial.print(sync_wait_ms);
        Serial.println("ms before beaconing");
    }

    void loop(){
        common_loop();
        if (!synced && millis() - boot_ms >= sync_wait_ms) {
            synced = true;
            send_initial_beacon = true;
            Serial.print("[SYNC] 0x");
            Serial.print(config.address, HEX);
            Serial.println(" bootstrap timeout -> synced (sending initial beacon)");
        }
        SSTWR_respond();
        send_beacon();
    }

    void send_beacon(){
        if (!synced) return;

        uint32_t systime = dwt_readsystimestamphi32();
        uint64_t synctime = ts_sync_base + systime;
        
        uint64_t superframe_seq = synctime / DynMac::superframe_duration_ticks;
        if(!send_initial_beacon && superframe_seq % DynMac::n_anchors != (config.address - 0xA0 - 1)) return; // it's not our time to send a beacon

        uint64_t nextBeaconTxTime = (superframe_seq + 1) * DynMac::superframe_duration_ticks;
        
        // Wait until shortly before the beacon slot so we keep listening for ranging polls.
        if(nextBeaconTxTime - synctime > 2 * DynMac::slot_duration_ticks)
            return;
        if (nextBeaconTxTime < synctime + MS_TO_DWT_TIME * 2)
            return; // past deadline

        dwt_forcetrxoff(); // turn off RX before sending beacon
        drainDbRxBuffers();
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK | SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR); // reset status

        beaconmsg.synctime = nextBeaconTxTime;
        dwt_writetxdata(sizeof(beaconmsg), (uint8_t*)&beaconmsg, 0);   /* Zero offset in TX buffer. */
        dwt_writetxfctrl(sizeof(beaconmsg) + DWT_FRAME_CRC_LEN, 0, 1); 

        //schedule send, taking possible rollover into account
        if(nextBeaconTxTime - ts_sync_base <= UINT32_MAX)
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base);
        else{
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base - (1ULL << 32));
        }

        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
        int ret = dwt_starttx(DWT_START_TX_DELAYED);

        if (ret != 0)
        {
            Serial.print("[BCN] 0x");
            Serial.print(config.address, HEX);
            Serial.print(" FAIL ret=");
            Serial.println(ret);
            return;
        }

        /* Poll DW IC until TX frame sent event set. */
        uint32_t tx_start_ms = millis();
        while (!(status_reg = dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
        {
            if (millis() - tx_start_ms > 50)
            {
                dwt_forcetrxoff();
                Serial.print("[BCN] 0x");
                Serial.print(config.address, HEX);
                Serial.println(" TX timeout");
                return;
            }
        }
        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
        send_initial_beacon = false;

        Serial.print("[BCN] 0x");
        Serial.print(config.address, HEX);
        Serial.print(" sf=");
        Serial.println((uint32_t)(superframe_seq + 1));
    }

    bool is_rx_active() const
    {
        uint32_t state = dwt_read32bitreg(SYS_STATE_LO_ID);
        uint8_t rx_state = (state >> 8) & 0x0F;
        return rx_state != 0x00;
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

    void releaseDbRxBuffer()
    {
        dwt_write8bitoffsetreg(
            RDB_STATUS_ID,
            0,
            db_buf1 ? RDB_STATUS_CLEAR_BUFF1_EVENTS : RDB_STATUS_CLEAR_BUFF0_EVENTS);
        dwt_signal_rx_buff_free();
        db_buf1 = !db_buf1;
    }

    void drainDbRxBuffers()
    {
        uint8_t pending_rx;
        while (hasActiveRxFrame(pending_rx = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0)))
        {
            syncDbBufferToStatus(pending_rx);
            releaseDbRxBuffer();
        }
    }

    void SSTWR_respond(){
        /* Activate reception immediately if no buffered frame is already waiting. */
        uint32_t frame_len;
        int ret;
        long iters = 0;
        uint32_t resp_tx_time;
        unsigned long startms = millis();

        uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);
        status_reg = dwt_read32bitreg(SYS_STATUS_ID);

        if (!hasActiveRxFrame(rxstatus))
        {
            if (!is_rx_active())
            {
                dwt_forcetrxoff();
                dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR);
                dwt_setrxtimeout(9 * 1000);
                dwt_rxenable(DWT_START_RX_IMMEDIATE);
            }

            /* Poll for reception of a frame or error/timeout. */
            while (!hasActiveRxFrame(rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0)) &&
                   !((status_reg = dwt_read32bitreg(SYS_STATUS_ID)) & (SYS_STATUS_ALL_RX_ERR | SYS_STATUS_RXFTO_BIT_MASK)))
            {
                if(iters % 1000 == 0 && millis() - startms >= 1000){
                    Serial.println("[RX]  spinlock timeout");
                    dwt_forcetrxoff();
                    drainDbRxBuffers();
                    dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR);
                    return;
                }
                iters++;
            }
        }

        static uint32_t dbg_ms = 0;
        static uint32_t fto_cnt = 0;
        static uint32_t rx_cnt = 0;
        static uint32_t last_len = 0;
        if (millis() - dbg_ms >= 1000) {
            dbg_ms = millis();
            Serial.print("[DBG] db=");
            Serial.print(db_buf1);
            Serial.print(" rdb=0x");
            Serial.print(dwt_read8bitoffsetreg(RDB_STATUS_ID, 0), HEX);
            Serial.print(" sys=0x");
            Serial.print(dwt_read32bitreg(SYS_STATUS_ID), HEX);
            Serial.print(" st=0x");
            Serial.print(dwt_read32bitreg(SYS_STATE_LO_ID), HEX);
            Serial.print(" fto=");
            Serial.print(fto_cnt);
            Serial.print(" rx=");
            Serial.print(rx_cnt);
            Serial.print(" llen=");
            Serial.println(last_len);
        }

        if (hasActiveRxFrame(rxstatus))
        {
            rx_cnt++;
            syncDbBufferToStatus(rxstatus);
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);

            /* A frame has been received, read it into the local buffer. */
            frame_len = readDbRxFrameLen();
            last_len = frame_len;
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


                    /* Retrieve poll reception timestamp from active double buffer. */
                    poll_rx_ts = get_rx_timestamp_u64();

                    /* Compute response message transmission time. See NOTE 7 below. */
                    resp_tx_time = (poll_rx_ts + ((uint64_t)POLL_RX_TO_RESP_TX_DLY_UUS * UUS_TO_DWT_TIME)) >> 8;
                    dwt_setdelayedtrxtime(resp_tx_time);

                    /* Response TX timestamp is the transmission time we programmed plus the antenna delay. */
                    resp_tx_ts = (((uint64_t)(resp_tx_time & 0xFFFFFFFEUL)) << 8) + TX_ANT_DLY;

                    
                    uint64_t resptime = resp_tx_ts - poll_rx_ts;
                    
                    /* Write all timestamps in the final message. See NOTE 8 below. */
                    // resp_msg_set_ts(&tx_resp_msg[RESP_MSG_POLL_RX_TS_IDX], poll_rx_ts);
                    // resp_msg_set_ts(&tx_resp_msg[RESP_MSG_RESP_TX_TS_IDX], resp_tx_ts);
                    rangerespmsg.resp_delay = (uint32_t)resptime;
                    
                    uint32_t rxsystime = (uint32_t)(poll_rx_ts >> 8);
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
                    
                    // Double-buffered AUTO mode leaves RX active after the poll; stop it before delayed TX.
                    dwt_forcetrxoff();
                    dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
                    ret = dwt_starttx(DWT_START_TX_DELAYED);

                    /* If dwt_starttx() returns an error, abandon this ranging exchange and proceed to the next one. */
                    if (ret == DWT_SUCCESS)
                    {
                        /* Poll DW IC until TX frame sent event set. */
                        uint32_t tx_wait_ms = millis();
                        while (!(dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
                        {
                            if (millis() - tx_wait_ms > 50)
                            {
                                Serial.print("[RSP] TXFRS timeout to=0x");
                                Serial.print(rangerespmsg.receiver, HEX);
                                Serial.print(" sys=0x");
                                Serial.print(dwt_read32bitreg(SYS_STATUS_ID), HEX);
                                Serial.print(" st=0x");
                                Serial.print(dwt_read32bitreg(SYS_STATE_LO_ID), HEX);
                                Serial.print(" rdb=0x");
                                Serial.println(dwt_read8bitoffsetreg(RDB_STATUS_ID, 0), HEX);
                                dwt_forcetrxoff();
                                releaseDbRxBuffer();
                                return;
                            }
                        };
                        
                        /* Clear TXFRS event. */
                        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK);
                        
                        /* Increment frame sequence number after transmission. */
                        frame_seq_nb++;

                        Serial.print("[RSP] to=0x");
                        Serial.print(rangerespmsg.receiver, HEX);
                        Serial.print(" delay=");
                        Serial.print(rangerespmsg.resp_delay >> 8);
                        Serial.print(" dt=");
                        Serial.println(rangerespmsg.synctime_delta);
                    }else{
                        dwt_writefastCMD(CMD_TXRXOFF);

                        uint16_t checkTxOK = dwt_read8bitoffsetreg(SYS_STATUS_ID, 3);
                        Serial.print("[RSP] FAIL to=0x");
                        Serial.print(rangerespmsg.receiver, HEX);
                        Serial.print(" ret=");
                        Serial.print(ret);
                        Serial.print(" sys=0x");
                        Serial.print(dwt_read32bitreg(SYS_STATE_LO_ID), HEX);
                        Serial.print(" hpd=0x");
                        Serial.println((checkTxOK & (SYS_STATUS_HPDWARN_BIT_MASK>>24)), HEX);
                    }

                    //syncing
                    sync_meshtime(rxtagrangemsg->synctime, rxsystime);
                    if (!synced) {
                        synced = true;
                        send_initial_beacon = false;
                        Serial.print("[SYNC] 0x");
                        Serial.print(config.address, HEX);
                        Serial.println(" synced via tag poll");
                    }
                }else{
                    // Poll addressed to a different anchor; ignore quietly to keep logs readable.
                }
            }else if (frame_len == sizeof(BeaconPacket) + DWT_FRAME_CRC_LEN){
                dwt_readrxdata(rx_buffer, frame_len, 0);
                BeaconPacket* rxbeacon = (BeaconPacket*)&rx_buffer;
                if (rxbeacon->msgtype == Beacon &&
                    rxbeacon->sender >= 0xA1 &&
                    rxbeacon->sender < 0xA1 + DynMac::n_anchors &&
                    rxbeacon->sender != config.address) {
                    uint64_t bcn_rx_ts = get_rx_timestamp_u64();
                    uint32_t bcn_rxsystime = (uint32_t)(bcn_rx_ts >> 8);
                    sync_meshtime(rxbeacon->synctime, bcn_rxsystime);
                    if (!synced) {
                        synced = true;
                        send_initial_beacon = false;
                        Serial.print("[SYNC] 0x");
                        Serial.print(config.address, HEX);
                        Serial.print(" synced via BCN A");
                        Serial.println(rxbeacon->sender - 0xA0);
                    }
                }
            }else if (frame_len == sizeof(DynRangeRespPacket) + DWT_FRAME_CRC_LEN){
                // Overheard another anchor's response; ignore.
            }else{
                Serial.print("[RX]  unexpected len=");
                Serial.println(frame_len);
            }
            releaseDbRxBuffer();
        }
        else if(status_reg & SYS_STATUS_RXFTO_BIT_MASK){
            fto_cnt++;
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFTO_BIT_MASK);
        }
        else
        {
            Serial.print("[RX]  err sys=0x");
            Serial.println(status_reg, HEX);
            dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_ALL_RX_ERR);
        }
    }
};
