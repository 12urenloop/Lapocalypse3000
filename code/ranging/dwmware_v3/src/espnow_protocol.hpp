#pragma once

#include <Arduino.h>
#include <WiFi.h>
#include <esp_now.h>

inline constexpr uint8_t kEspNowChannel = 7;
inline uint8_t kGatewayMac[] = {0x34, 0x86, 0x5D, 0xFD, 0x54, 0x08};

struct __attribute__((packed)) PacketHeader
{
    uint8_t source;
    uint8_t destination;
};

struct __attribute__((packed)) TagMsg
{
    uint64_t timestamp;
    double distance;
    uint8_t tag_id;
};

inline void setup_espnow()
{
    WiFi.mode(WIFI_STA);
    WiFi.setChannel(kEspNowChannel);

    if (esp_now_init() != ESP_OK)
    {
        ESP.restart();
    }

    esp_now_peer_info_t peer{};
    memcpy(peer.peer_addr, kGatewayMac, sizeof(kGatewayMac));
    peer.channel = kEspNowChannel;
    peer.encrypt = false;
    esp_now_add_peer(&peer);

    Serial.print("ESP32 MAC Address: ");
    Serial.println(WiFi.macAddress());
}
