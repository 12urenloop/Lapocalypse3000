use bevy::prelude::*;

#[derive(Resource, Debug, Clone, Copy)]
pub struct MacTimingParams {
    /// Total duration of one superframe in microseconds (e.g. 400 ms = 400,000 us)
    pub superframe_duration_us: u64,
    /// Duration of an individual time slot (e.g. 8 ms = 8,000 us)
    pub slot_duration_us: u64,
    /// Total slots per superframe (default 50)
    pub num_slots: u16,
    /// Slot 0 is dedicated to Anchor synchronization beacons
    pub beacon_slot: u16,
    /// Timeout after which an anchor is considered out of range if no frames heard (e.g. 350 ms)
    pub anchor_timeout_us: u64,
    /// Maximum sub-rounds a tag will attempt if slot capacity is abundant
    pub max_sub_rounds: u8,
}

impl Default for MacTimingParams {
    fn default() -> Self {
        Self {
            superframe_duration_us: 400_000, // 400 ms -> 2.5 Hz base superframe rate
            slot_duration_us: 8_000,         // 8 ms per slot
            num_slots: 50,                   // 50 slots * 8 ms = 400 ms (slot count unchanged)
            beacon_slot: 0,
            // Keep the same 3.5-superframe timeout window so anchors don't expire
            // between the once-per-superframe beacons.
            anchor_timeout_us: 1_400_000,    // 3.5 missed superframes
            max_sub_rounds: 4,               // up to 4x frequency (10 Hz) when slots allow
        }
    }
}

impl MacTimingParams {
    pub fn current_superframe(&self, time_us: u64) -> u32 {
        (time_us / self.superframe_duration_us) as u32
    }

    pub fn current_slot(&self, time_us: u64) -> u16 {
        let offset = time_us % self.superframe_duration_us;
        ((offset / self.slot_duration_us) as u16).min(self.num_slots - 1)
    }

    pub fn slot_start_time_us(&self, superframe_seq: u32, slot_idx: u16) -> u64 {
        (superframe_seq as u64) * self.superframe_duration_us + (slot_idx as u64) * self.slot_duration_us
    }

    pub fn time_into_slot_us(&self, time_us: u64) -> u64 {
        (time_us % self.superframe_duration_us) % self.slot_duration_us
    }
}
