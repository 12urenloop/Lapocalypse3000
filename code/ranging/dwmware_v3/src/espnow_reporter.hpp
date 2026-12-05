#pragma once

#include "espnow_protocol.hpp"
#include "env/tagconfig.hpp"
#include "types/taginfo.hpp"
#include "uwb/ranging_types.hpp"

#ifndef USEWIFI
#define USEWIFI true
#endif

struct __attribute__((packed)) Packet
{
    PacketHeader header;
    TagMsg tagmsgs[N_TAGS];
};

inline void anchorOnReceive(const esp_now_recv_info_t *info, const uint8_t *data, int len)
{
    esp_now_send(kGatewayMac, data, len);
}

inline Packet packet;

inline void sendData(byte *anchorIds, TagState *distances, uint8_t anchor_id)
{
    packet.header.source = anchor_id;
    packet.header.destination = 0xFF;

    int packetind = 0;
    for (int i = 0; i < N_TAGS; i++)
    {
        if (distances[i].size <= 0)
            continue;

        packet.tagmsgs[packetind].distance = filterDistance(&distances[i]);
        packet.tagmsgs[packetind].timestamp = distances[i].timestamp;
        packet.tagmsgs[packetind].tag_id = i + 1;
        packetind++;

        distances[i].size = 0;
    }

    if (packetind >= 1)
    {
        auto *esp_packet = reinterpret_cast<uint8_t *>(&packet);
        esp_now_send(kGatewayMac, esp_packet, sizeof(PacketHeader) + packetind * sizeof(TagMsg));
    }
}
