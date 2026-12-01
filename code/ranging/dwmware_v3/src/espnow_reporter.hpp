#pragma once

#include "types/taginfo.hpp"
#include <WiFi.h>
#include <esp_now.h>
#include <types/taginfo.hpp>
#include <env/wificonfig.hpp>

#ifndef USEWIFI
#define USEWIFI true
#endif

#ifndef TAG_ID
#define TAG_ID 1
#endif

#ifndef ANCHOR_ID
#define ANCHOR_ID 0
#endif

#define GATEWAYMAC {0x34, 0x86, 0x5D, 0xFD, 0x54, 0x08}
#define ANCHOR1MAC {0xB0, 0xCB, 0xD8, 0xC7, 0x79, 0x48}

#if ANCHOR_ID == 2
// uint8_t nextHop[] = ANCHOR1MAC;
uint8_t nextHop[] = GATEWAYMAC;
#else
uint8_t nextHop[] = GATEWAYMAC;
#endif
constexpr uint8_t CHANNEL = 7;

struct __attribute__((packed)) PacketHeader
{
    uint8_t source;      // Original node ID
    uint8_t destination; // Usually receiver ID
};

struct __attribute__((packed)) TagMsg
{
    uint64_t timestamp;
    double distance;
    uint8_t tag_id;
};

struct __attribute__((packed)) Packet
{
    PacketHeader header;
    TagMsg tagmsgs[N_TAGS];
};

inline void anchorOnReceive(const esp_now_recv_info_t *info, const uint8_t *data, int len)
{
    esp_now_send(nextHop, data, len);
}

inline void setup_espnow()
{
    WiFi.mode(WIFI_STA);
    WiFi.setChannel(CHANNEL);

    if (esp_now_init() != ESP_OK)
    {
        esp_restart();
    }

    esp_now_peer_info_t peer{};

    memcpy(peer.peer_addr, nextHop, 6);
    peer.channel = CHANNEL;
    peer.encrypt = false;

    esp_now_add_peer(&peer);

    Serial.print("ESP32 MAC Address: ");
    Serial.println(WiFi.macAddress());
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
        esp_now_send(nextHop, esp_packet, sizeof(PacketHeader) + packetind * sizeof(TagMsg));
    }
}
