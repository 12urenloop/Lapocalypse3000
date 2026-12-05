#pragma once
#ifndef INFOSTRING
#define INFOSTRING "LP3K device"
#endif

#include "espnow_protocol.hpp"
#include "serial_commands.hpp"

inline void on_data_received(const esp_now_recv_info_t *info, const uint8_t *data, int len)
{
    if (len < static_cast<int>(sizeof(PacketHeader) + sizeof(TagMsg)))
    {
        Serial.printf("Invalid packet size: %d\n", len);
        return;
    }

    const uint16_t message_count = (len - sizeof(PacketHeader)) / sizeof(TagMsg);
    PacketHeader header;
    memcpy(&header, data, sizeof(header));

    Serial.print(header.source);

    for (uint16_t i = 0; i < message_count; ++i)
    {
        TagMsg tag;
        memcpy(&tag,
               data + sizeof(PacketHeader) + i * sizeof(TagMsg),
               sizeof(tag));

        Serial.printf(
            " | %u=%.3f@%llu",
            tag.tag_id,
            tag.distance,
            tag.timestamp
        );
    }
    Serial.println();
}

inline void gateway_setup()
{
    Serial.begin(115200);

    setup_espnow();

    esp_now_register_recv_cb(on_data_received);

    Serial.println("ESP-NOW receiver ready");
}
inline void process_serial()
{
    static String buffer;
    serial_commands::process(Serial, buffer, INFOSTRING);
}

inline void gateway_loop()
{
    process_serial();
}
