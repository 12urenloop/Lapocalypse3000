use bevy::prelude::*;

#[derive(Resource, Debug, Clone)]
pub struct SimClock {
    /// Simulated time in microseconds
    pub sim_time_us: u64,
    /// Speed multiplier (0.1 = 10x slow-motion, 1.0 = real-time, 2.0 = 2x speed)
    pub time_scale: f32,
    /// Simulation paused flag
    pub is_paused: bool,
    /// Execute exactly one superframe or one step then pause
    pub single_step: bool,
    /// Sub-tick resolution in microseconds (e.g. 100 us = 0.1 ms per MAC tick)
    pub tick_dt_us: u64,
    /// Microsecond accumulator between engine frames
    pub fractional_us: f64,
}

impl Default for SimClock {
    fn default() -> Self {
        Self {
            sim_time_us: 0,
            // Default to simulating 10 times slower (0.1x time scale) for smooth inspection
            // and greatly reduced CPU load, with metrics normalized to 1.0x normal speed.
            time_scale: 0.1,
            is_paused: false,
            single_step: false,
            tick_dt_us: 100, // 100 us sub-tick for high fidelity TWR and radio simulation
            fractional_us: 0.0,
        }
    }
}

impl SimClock {
    pub fn sim_time_sec(&self) -> f64 {
        self.sim_time_us as f64 / 1_000_000.0
    }
}
