#include <Arduino.h>
#include <WiFi.h>

uint64_t getDeviceAddress() {
    return ESP.getEfuseMac();
}