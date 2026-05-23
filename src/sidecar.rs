use std::fmt::Write as _;

use crate::LOOPS_PER_SECOND;
use crate::metrics::Metrics;

pub const SCHEMA_VERSION: u32 = 1;

pub struct Sidecar<'a> {
    pub ts: u64,
    pub game_index: u32,
    pub git_sha: &'a str,
    pub strategy: &'a str,
    pub map: &'a str,
    pub difficulty: &'a str,
    pub opponent_race: &'a str,
    pub actual_enemy_race: Option<&'a str>,
    pub result: &'a str,
    pub replay: &'a str,
    pub metrics: &'a Metrics,
}

impl Sidecar<'_> {
    pub fn write(&self, path: &str) -> std::io::Result<()> {
        std::fs::write(path, self.to_json())
    }

    pub fn to_json(&self) -> String {
        let final_loop = self.metrics.total_loops;
        let final_seconds = final_loop as f64 / LOOPS_PER_SECOND;

        let mut s = String::new();
        s.push('{');
        write!(s, "\"schema\":{},", SCHEMA_VERSION).unwrap();
        write!(s, "\"ts\":{},", self.ts).unwrap();
        write!(s, "\"game_index\":{},", self.game_index).unwrap();
        write!(s, "\"git_sha\":{},", json_str(self.git_sha)).unwrap();
        write!(s, "\"strategy\":{},", json_str(self.strategy)).unwrap();
        write!(s, "\"map\":{},", json_str(self.map)).unwrap();
        write!(s, "\"difficulty\":{},", json_str(self.difficulty)).unwrap();
        write!(s, "\"opponent_race\":{},", json_str(self.opponent_race)).unwrap();
        write!(
            s,
            "\"actual_enemy_race\":{},",
            match self.actual_enemy_race {
                Some(r) => json_str(r),
                None => "null".into(),
            },
        )
        .unwrap();
        write!(s, "\"result\":{},", json_str(self.result)).unwrap();
        write!(s, "\"replay\":{},", json_str(self.replay)).unwrap();
        write!(s, "\"final_loop\":{},", final_loop).unwrap();
        write!(s, "\"final_seconds\":{:.1},", final_seconds).unwrap();
        write!(s, "\"metrics\":{{").unwrap();
        write!(
            s,
            "\"supply_block_loops\":{},",
            self.metrics.supply_block_loops
        )
        .unwrap();
        write!(
            s,
            "\"supply_block_seconds\":{:.1},",
            self.metrics.supply_block_seconds()
        )
        .unwrap();
        write!(
            s,
            "\"idle_larva_loop_sum\":{},",
            self.metrics.idle_larva_loop_sum
        )
        .unwrap();
        write!(
            s,
            "\"idle_larva_per_loop\":{:.3},",
            self.metrics.idle_larva_per_loop()
        )
        .unwrap();
        write!(
            s,
            "\"inject_uptime_mean\":{:.3},",
            self.metrics.inject_uptime()
        )
        .unwrap();
        write!(s, "\"hatcheries\":{}", self.metrics.inject_by_hatch.len()).unwrap();
        s.push_str("},");

        s.push_str("\"snapshots\":[");
        for (i, snap) in self.metrics.snapshots.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            write!(
                s,
                "{{\"loop\":{},\"t\":{:.1},\"minerals\":{},\"vespene\":{},\"supply_used\":{},\"supply_cap\":{},\"workers\":{},\"army_supply\":{},\"larvas\":{}}}",
                snap.loop_,
                snap.loop_ as f64 / LOOPS_PER_SECOND,
                snap.minerals,
                snap.vespene,
                snap.supply_used,
                snap.supply_cap,
                snap.workers,
                snap.army_supply,
                snap.larvas,
            )
            .unwrap();
        }
        s.push(']');
        s.push('}');
        s
    }
}

pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                write!(out, "\\u{:04x}", c as u32).unwrap();
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn git_sha() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string())
}
