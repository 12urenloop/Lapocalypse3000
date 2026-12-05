#pragma once

#include <Arduino.h>
#include <stdint.h>

#ifndef DISTBUFSIZE
#define DISTBUFSIZE 5
#endif

struct TagState
{
    double distances[DISTBUFSIZE] = {-10.0, -10.0, -10.0, -10.0, -10.0};
    uint64_t timestamp = 0;
    bool consumed = true;
    uint8_t size = 0;
};

inline double filterDistance(TagState *tagstate)
{
    if (tagstate->size == 0)
        return -10.0;
    double maxv = tagstate->distances[0];
    size_t maxi = 0;

    size_t size = min((uint8_t)DISTBUFSIZE, tagstate->size);
    for (size_t i = 0; i < size; i++)
    {
        if (tagstate->distances[i] > maxv)
        {
            maxv = tagstate->distances[i];
            maxi = i;
        }
    }

    double minv = tagstate->distances[0];
    size_t mini = 0;
    for (size_t i = 1; i < size; i++)
    {
        if (tagstate->distances[i] < minv)
        {
            minv = tagstate->distances[i];
            mini = i;
        }
    }

    if (size <= 2)
        return minv;

    double sum = 0.0;
    for (size_t i = 0; i < size; i++)
    {
        if (i == mini || i == maxi)
            continue;
        sum += tagstate->distances[i];
    }

    return sum / (size - 2);
}
