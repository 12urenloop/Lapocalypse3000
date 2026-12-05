#include <nrf.h>

uint64_t getDeviceAddress() {
    uint64_t address = NRF_FICR->DEVICEADDR[0];

    address |=
        (uint64_t)(NRF_FICR->DEVICEADDR[1] & 0xFFFF) << 32;

    Serial.print("BT address: ");
    Serial.print((uint32_t)(address >> 32), HEX);
    Serial.println((uint32_t)address, HEX);

    return address;
}