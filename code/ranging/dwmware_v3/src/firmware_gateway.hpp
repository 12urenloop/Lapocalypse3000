#pragma once

#include "gateway.hpp"

inline void firmware_setup()
{
    gateway_setup();
}

inline void firmware_loop()
{
    gateway_loop();
}
