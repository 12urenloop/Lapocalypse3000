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

    /* Which tag was last seen in each superframe slot, and when (mesh ticks). */
    TagSlotInfo tagSlots[DynMac::n_slots];

    /* Initial sync state */
    bool synced = false;
    bool send_initial_beacon = false;
    uint32_t boot_ms = 0;
    uint32_t sync_wait_ms = 0;

    


    SSTWR_Responder(UWB_Common::Config cconfig){
        UWB_Common::config = cconfig;
    }

    // Record that `tag` transmitted in the slot containing mesh time `mesh_tx_time`.
    // Kept inline and branch-light so it is safe to call in the RX path; call it
    // after scheduling/sending the response so it never delays the ranging reply.
    inline void recordTagSlot(uint8_t tag, uint64_t mesh_tx_time)
    {
        if (tag < 0xB1 || tag > 0xBF)
            return;
        uint32_t slot = (uint32_t)((mesh_tx_time % DynMac::superframe_duration_ticks) /
                                   DynMac::slot_duration_ticks);
        if (slot >= DynMac::n_slots)
            return;
        TagSlotInfo &info = tagSlots[slot];
        info.tag = tag;
        info.lastRX = mesh_tx_time;
    }

    inline uint8_t tagForSlot(uint8_t slot) const
    {
        return slot < DynMac::n_slots ? tagSlots[slot].tag : 0;
    }

    inline uint64_t lastUsedForSlot(uint8_t slot) const
    {
        return slot < DynMac::n_slots ? tagSlots[slot].lastRX : 0;
    }

    // Populate beacon slot-usage bitmap: slots used within the last
    // slot_used_window_superframes superframe durations relative to `now`.
    void fillSlotBitmap(uint64_t now)
    {
        for (uint8_t i = 0; i < DynMac::slot_bitmap_bytes; i++)
            beaconmsg.slots_used[i] = 0;
        for (uint8_t slot = 0; slot < DynMac::n_slots; slot++) {
            uint64_t last = tagSlots[slot].lastRX;
            if (last == 0 || now < last)
                continue;
            if (now - last < DynMac::slot_used_window_ticks)
                beaconmsg.slots_used[slot / 8] |= (uint8_t)(1u << (slot % 8));
        }
    }


    void setup()
    {
        UWB_Common::setup();

        setupDoubleBufferedRx();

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
        fillSlotBitmap(nextBeaconTxTime);
        dwt_writetxdata(sizeof(beaconmsg), (uint8_t*)&beaconmsg, 0);   /* Zero offset in TX buffer. */
        dwt_writetxfctrl(sizeof(beaconmsg) + DWT_FRAME_CRC_LEN, 0, 1); 

        //schedule send, taking possible rollover into account
        if(nextBeaconTxTime - ts_sync_base <= UINT32_MAX)
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base);
        else{
            dwt_setdelayedtrxtime(nextBeaconTxTime - ts_sync_base - (1ULL << 32));
        }

        dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_TXFRS_BIT_MASK | SYS_STATUS_HPDWARN_BIT_MASK);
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

    void SSTWR_respond(){
        /* Activate reception immediately if no buffered frame is already waiting. */
        uint32_t frame_len;
        int ret;
        long iters = 0;
        uint32_t resp_tx_time;
        unsigned long startms = millis();

        uint8_t rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0);
        status_reg = 0;

        if (!hasActiveRxFrame(rxstatus))
        {
            if (!is_rx_active())
            {
                dwt_forcetrxoff();
                drainDbRxBuffers();
                dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_ALL_RX_TO | SYS_STATUS_ALL_RX_ERR);
                dwt_setrxtimeout(0);
                dwt_rxenable(DWT_START_RX_IMMEDIATE);
            }

            /* Poll RDB_STATUS on every pass for low detection latency; only check
             * SYS_STATUS periodically so frame detection isn't delayed by extra SPI. */
            while (!hasActiveRxFrame(rxstatus = dwt_read8bitoffsetreg(RDB_STATUS_ID, 0)))
            {
                if ((iters & 0x0F) == 0)
                {
                    status_reg = dwt_read32bitreg(SYS_STATUS_ID);
                    if (status_reg & SYS_STATUS_ALL_RX_ERR)
                        break;
                }
                /* Return periodically so send_beacon() can run; keep RX active (no timeout). */
                if ((iters & 0xFF) == 0 && (millis() - startms) >= 5)
                {
                    return; //RX still active
                }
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

        if (hasActiveRxFrame(rxstatus))
        {
            bool rx_status_cleared = false;
            syncDbBufferToStatus(rxstatus);

            /* Wait for CIA to finish so RX_FINFO/RX_TIME in the diagnostic set
             * for this buffer are valid before reading them. */
            uint8_t cia_status = rxstatus;
            if (!waitForRxCiaDone(cia_status)) {
                Serial.println("[RX]  CIADONE timeout");
                dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
                releaseDbRxBuffer();
                return;
            }

            /* A frame has been received, read it into the local buffer. */
            frame_len = readDbRxFrameLen();
            if (frame_len == sizeof(DynTagRangePacket) + DWT_FRAME_CRC_LEN)
            {
                dwt_readrxdata(rx_buffer, frame_len, 0);
                rxtagrangemsg = (DynTagRangePacket*)&rx_buffer;

                /* Check that the frame is a poll sent by "SS TWR initiator" example.
                 * As the sequence number field of the frame is not relevant, it is cleared to simplify the validation of the frame. */
                if (rxtagrangemsg->receiver == config.address) // if destination is our address
                {
                    /* Retrieve poll reception timestamp from active double buffer. */
                    poll_rx_ts = get_rx_timestamp_u64();
                    {
                        uint32_t now_hi = dwt_readsystimestamphi32();
                        uint32_t poll_hi = (uint32_t)(poll_rx_ts >> 8);
                        if (!isRxTimestampFresh(poll_hi, now_hi)) {
                            uint8_t ts2[5];
                            dwt_readrxtimestamp(ts2);
                            uint64_t ts2u = 0;
                            for (int ti = 4; ti >= 0; ti--) { ts2u <<= 8; ts2u |= ts2[ti]; }
                            uint32_t hi2 = (uint32_t)(ts2u >> 8);
                            uint32_t now2 = dwt_readsystimestamphi32();
                            if (isRxTimestampFresh(hi2, now2)) {
                                poll_rx_ts = ts2u;
                            } else {
                                Serial.println("[TSBAD] drop poll");
                                dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
                                releaseDbRxBuffer();
                                return;
                            }
                        }
                    }

                    /* Compute response message transmission time. See NOTE 7 below. */
                    resp_tx_time = (poll_rx_ts + ((uint64_t)POLL_RX_TO_RESP_TX_DLY_UUS * UUS_TO_DWT_TIME)) >> 8;
                    dwt_setdelayedtrxtime(resp_tx_time);

                    /* Response TX timestamp is the transmission time we programmed plus the antenna delay. */
                    resp_tx_ts = (((uint64_t)(resp_tx_time & 0xFFFFFFFEUL)) << 8) + TX_ANT_DLY;

                    uint64_t resptime = resp_tx_ts - poll_rx_ts;

                    /* Write all timestamps in the final message. See NOTE 8 below. */
                    rangerespmsg.resp_delay = (uint32_t)resptime;

                    uint32_t rxsystime = (uint32_t)(poll_rx_ts >> 8);
                    if(rxtagrangemsg->synctime < ts_sync_base + rxsystime){
                        rangerespmsg.synctime_delta = (ts_sync_base + rxsystime) - rxtagrangemsg->synctime;
                    }else{
                        rangerespmsg.synctime_delta = 0;
                    }

                    /* Write and send the response message. See NOTE 9 below. */
                    rangerespmsg.receiver = rxtagrangemsg->sender;  // receiver is the sender of the received packet
                    dwt_writetxdata(sizeof(rangerespmsg), (uint8_t*)&rangerespmsg, 0);   /* Zero offset in TX buffer. */
                    dwt_writetxfctrl(sizeof(rangerespmsg) + DWT_FRAME_CRC_LEN, 0, 1);            /* Zero offset in TX buffer, ranging. */

                    // Double-buffered AUTO mode leaves RX active after the poll; stop it before delayed TX.
                    dwt_forcetrxoff();
                    dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK | SYS_STATUS_TXFRS_BIT_MASK | SYS_STATUS_HPDWARN_BIT_MASK);
                    rx_status_cleared = true;
                    ret = dwt_starttx(DWT_START_TX_DELAYED);

                    /* If dwt_starttx() returns an error, abandon this ranging exchange and proceed to the next one. */
                    if (ret == DWT_SUCCESS)
                    {
                        /* Poll DW IC until TX frame sent event set. */
                        uint32_t tx_wait_ms = millis();
                        while (!(dwt_read32bitreg(SYS_STATUS_ID) & SYS_STATUS_TXFRS_BIT_MASK))
                        {
                            if (millis() - tx_wait_ms > DynMac::slot_duration_ticks / MS_TO_DWT_TIME)
                            {
                                Serial.print("[RSP] TXFRS timeout to=");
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

                        // Release the RX buffer before serial logging so the next poll isn't delayed.
                        releaseDbRxBuffer();

                        // Response is already on the air; record tag/slot usage now.
                        recordTagSlot(rxtagrangemsg->sender, rxtagrangemsg->synctime);

                        Serial.print("[RSP] to=0x");
                        Serial.print(rangerespmsg.receiver, HEX);
                        Serial.print(" delay=");
                        Serial.print(rangerespmsg.resp_delay >> 8);
                        Serial.print(" dt=");
                        Serial.println(rangerespmsg.synctime_delta);

                        //syncing
                        sync_meshtime(rxtagrangemsg->synctime, rxsystime);
                        if (!synced) {
                            synced = true;
                            send_initial_beacon = false;
                            Serial.print("[SYNC] 0x");
                            Serial.print(config.address, HEX);
                            Serial.println(" synced via tag poll");
                        }
                        return;
                    }else{
                        uint32_t sys_fail = dwt_read32bitreg(SYS_STATUS_ID);
                        uint32_t st_fail = dwt_read32bitreg(SYS_STATE_LO_ID);
                        dwt_writefastCMD(CMD_TXRXOFF);

                        Serial.print("[RSP] FAIL to=0x");
                        Serial.print(rangerespmsg.receiver, HEX);
                        Serial.print(" ret=");
                        Serial.print(ret);
                        Serial.print(" sys=0x");
                        Serial.print(sys_fail, HEX);
                        Serial.print(" st=0x");
                        Serial.println(st_fail, HEX);
                        releaseDbRxBuffer();
                        recordTagSlot(rxtagrangemsg->sender, rxtagrangemsg->synctime);
                        return;
                    }
                }else{
                    // Poll addressed to a different anchor; still record which tag
                    // used this slot, but ignore it for ranging and keep logs quiet.
                    recordTagSlot(rxtagrangemsg->sender, rxtagrangemsg->synctime);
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
                    if (!isRxTimestampFresh(bcn_rxsystime, dwt_readsystimestamphi32())) {
                        Serial.println("[TSBAD] drop bcn");
                    } else {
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
                }
            }else if (frame_len == sizeof(DynRangeRespPacket) + DWT_FRAME_CRC_LEN){
                // Overheard another anchor's response; ignore.
            }else{
                Serial.print("[RX]  unexpected len=");
                Serial.println(frame_len);
            }
            if (!rx_status_cleared)
                dwt_write32bitreg(SYS_STATUS_ID, SYS_STATUS_RXFCG_BIT_MASK);
            releaseDbRxBuffer();
        }
        else if(status_reg & SYS_STATUS_RXFTO_BIT_MASK){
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
