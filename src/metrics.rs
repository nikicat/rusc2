use std::collections::HashMap;

use crate::LOOPS_PER_SECOND;

pub const SNAPSHOT_INTERVAL_LOOPS: u32 = 224; // ~10s of game time

#[derive(Default)]
pub struct Snapshot {
    pub loop_: u32,
    pub minerals: u32,
    pub vespene: u32,
    pub supply_used: u32,
    pub supply_cap: u32,
    pub workers: u32,
    pub army_supply: u32,
    pub larvas: u32,
}

#[derive(Default)]
pub struct Metrics {
    pub total_loops: u32,
    pub supply_block_loops: u32,
    pub idle_larva_loop_sum: u64,
    /// hatch_tag -> (loops_alive_ready, loops_with_buff, first_seen_loop)
    pub inject_by_hatch: HashMap<u64, (u32, u32, u32)>,
    pub snapshots: Vec<Snapshot>,
    pub last_snapshot_loop: u32,
}

impl Metrics {
    pub fn inject_uptime(&self) -> f64 {
        let (alive, buff) =
            self.inject_by_hatch
                .values()
                .fold((0u64, 0u64), |(a, b), (alive, buff, _)| {
                    (a + *alive as u64, b + *buff as u64)
                });
        if alive == 0 {
            0.0
        } else {
            buff as f64 / alive as f64
        }
    }

    pub fn supply_block_seconds(&self) -> f64 {
        self.supply_block_loops as f64 / LOOPS_PER_SECOND
    }

    pub fn idle_larva_per_loop(&self) -> f64 {
        if self.total_loops == 0 {
            0.0
        } else {
            self.idle_larva_loop_sum as f64 / self.total_loops as f64
        }
    }
}

