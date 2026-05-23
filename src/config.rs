//! TOML configuration: strategies (bot tunables) and batches (campaigns).
//!
//! A *strategy* is a named set of scalar tunables that the bot reads at
//! runtime in place of hardcoded constants. Adding new fields is backwards
//! compatible: missing entries fall back to `Default`, which matches the
//! current zerg-rush behavior baked into `bot.rs`.
//!
//! A *batch* describes a set of runs (race × map × games) so a multi-cell
//! experiment can be driven from one file instead of a long CLI string.

use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct StrategyConfig {
    pub name: String,
    pub description: String,
    pub economy: Economy,
    pub army: Army,
    pub supply: Supply,
}

impl Default for StrategyConfig {
    fn default() -> Self {
        Self {
            name: "default".into(),
            description: String::new(),
            economy: Economy::default(),
            army: Army::default(),
            supply: Supply::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Economy {
    pub worker_cap: u32,
    pub workers_per_base: u32,
    pub gas_workers_pre_speed: u32,
    pub gas_workers_post_speed: u32,
}

impl Default for Economy {
    fn default() -> Self {
        Self {
            worker_cap: 96,
            workers_per_base: 16,
            gas_workers_pre_speed: 3,
            gas_workers_post_speed: 0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Army {
    pub defense_radius: f32,
    pub attack_when_speed_progress: f32,
}

impl Default for Army {
    fn default() -> Self {
        Self {
            defense_radius: 25.0,
            attack_when_speed_progress: 0.8,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Supply {
    pub overlord_margin: u32,
    pub max_ordered_overlords: u32,
}

impl Default for Supply {
    fn default() -> Self {
        Self {
            overlord_margin: 3,
            max_ordered_overlords: 1,
        }
    }
}

/// Load `configs/strategies/<name>.toml`.
pub fn load_strategy(name: &str) -> Result<StrategyConfig, String> {
    let path = strategy_path(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    let mut cfg: StrategyConfig =
        toml::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))?;
    if cfg.name.is_empty() || cfg.name == "default" {
        cfg.name = name.to_string();
    }
    Ok(cfg)
}

pub fn strategy_path(name: &str) -> PathBuf {
    Path::new("configs/strategies").join(format!("{name}.toml"))
}

// --- Batches ---------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct BatchConfig {
    #[serde(default = "default_strategy")]
    pub strategy: String,
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    #[serde(default)]
    pub realtime: bool,
    /// Forfeit a game after this many game-loops. 0 disables the cap.
    /// Default ~20 in-game minutes (22.4 lps × 60 × 20 ≈ 27000).
    #[serde(default = "default_max_game_loops")]
    pub max_game_loops: u32,
    #[serde(default, rename = "run")]
    pub runs: Vec<BatchRun>,
}

fn default_strategy() -> String {
    "zerg_rush".into()
}
fn default_difficulty() -> String {
    "hard".into()
}
pub fn default_max_game_loops() -> u32 {
    27_000
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchRun {
    pub races: Vec<String>,
    pub maps: Vec<String>,
    #[serde(default = "default_games_per_cell")]
    pub games_per_cell: u32,
    /// Optional override of the batch-level strategy / difficulty.
    pub strategy: Option<String>,
    pub difficulty: Option<String>,
}

fn default_games_per_cell() -> u32 {
    1
}

pub fn load_batch(path: &Path) -> Result<BatchConfig, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("reading {}: {e}", path.display()))?;
    let cfg: BatchConfig =
        toml::from_str(&text).map_err(|e| format!("parsing {}: {e}", path.display()))?;
    if cfg.runs.is_empty() {
        return Err(format!(
            "{}: at least one [[run]] entry required",
            path.display()
        ));
    }
    Ok(cfg)
}
