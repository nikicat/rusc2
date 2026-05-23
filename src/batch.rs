use std::time::{SystemTime, UNIX_EPOCH};

use rust_sc2::prelude::*;

use crate::bot::Rusc2Bot;
use crate::cli::{Cli, difficulty_str, parse_difficulty, parse_race, race_str};
use crate::config::{
    BatchConfig, StrategyConfig, default_max_game_loops, load_batch, load_strategy,
};
use crate::sidecar::git_sha;

/// One concrete run: N games of (strategy, race, map, difficulty).
pub struct Cell {
    pub strategy: StrategyConfig,
    pub race: Race,
    pub map: String,
    pub difficulty: Difficulty,
    pub games: u32,
}

pub struct Plan {
    pub realtime: bool,
    /// Forfeit a game after this many game-loops; 0 disables.
    pub max_game_loops: u32,
    pub cells: Vec<Cell>,
}

pub fn run_batch(cli: &Cli) -> SC2Result<()> {
    let plan = expand_plan(cli).unwrap_or_else(|e| {
        eprintln!("error: {e}");
        std::process::exit(2);
    });
    run_plan(&plan)
}

/// Build a flat list of cells from either `--batch <file>` or the ad-hoc flags.
pub fn expand_plan(cli: &Cli) -> Result<Plan, String> {
    if let Some(path) = &cli.batch {
        let batch = load_batch(path)?;
        return Ok(plan_from_batch(batch, cli.realtime));
    }
    let strategy = load_strategy(&cli.strategy)?;
    let mut cells = Vec::new();
    for race in &cli.races {
        for map in &cli.maps {
            cells.push(Cell {
                strategy: strategy.clone(),
                race: *race,
                map: map.clone(),
                difficulty: cli.difficulty,
                games: cli.games_per_cell,
            });
        }
    }
    Ok(Plan {
        realtime: cli.realtime,
        max_game_loops: default_max_game_loops(),
        cells,
    })
}

fn plan_from_batch(batch: BatchConfig, cli_realtime: bool) -> Plan {
    let mut cells = Vec::new();
    let default_strategy = &batch.strategy;
    let default_difficulty = &batch.difficulty;
    for run in &batch.runs {
        let strategy_name = run.strategy.as_deref().unwrap_or(default_strategy);
        let strategy = match load_strategy(strategy_name) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("[batch] skipping run with bad strategy: {e}");
                continue;
            }
        };
        let diff_str = run.difficulty.as_deref().unwrap_or(default_difficulty);
        let difficulty = match parse_difficulty(diff_str) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("[batch] skipping run with bad difficulty: {e}");
                continue;
            }
        };
        for race_str in &run.races {
            let race = match parse_race(race_str) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("[batch] skipping {race_str}: {e}");
                    continue;
                }
            };
            for map in &run.maps {
                cells.push(Cell {
                    strategy: strategy.clone(),
                    race,
                    map: map.clone(),
                    difficulty,
                    games: run.games_per_cell,
                });
            }
        }
    }
    Plan {
        realtime: batch.realtime || cli_realtime,
        max_game_loops: batch.max_game_loops,
        cells,
    }
}

fn run_plan(plan: &Plan) -> SC2Result<()> {
    std::fs::create_dir_all("replays").ok();
    let sha = git_sha();
    let total: u32 = plan.cells.iter().map(|c| c.games).sum();
    let mut idx: u32 = 0;
    let mut wins = 0u32;
    let mut losses = 0u32;

    println!(
        "[batch] {total} games across {} cells | realtime={} max_loops={} sha={}",
        plan.cells.len(),
        plan.realtime,
        plan.max_game_loops,
        sha,
    );

    for cell in &plan.cells {
        for game_i in 0..cell.games {
            idx += 1;
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let replay_path = format!(
                "replays/rusc2-{ts}-g{game_i}-{}-vs{}-{}.SC2Replay",
                cell.strategy.name,
                race_str(cell.race),
                cell.map,
            );
            println!(
                "[batch] {idx}/{total} starting: {} vs {} on {} (replay={replay_path})",
                cell.strategy.name,
                race_str(cell.race),
                cell.map,
            );

            let mut bot = Rusc2Bot::default();
            bot.set_config(cell.strategy.clone());
            bot.set_max_game_loops(plan.max_game_loops);
            bot.set_context(
                cell.race,
                cell.map.clone(),
                difficulty_str(cell.difficulty).to_string(),
                replay_path.clone(),
                sha.clone(),
                idx,
                ts,
            );

            let outcome = run_vs_computer(
                &mut bot,
                Computer::new(cell.race, cell.difficulty, None),
                &cell.map,
                LaunchOptions {
                    save_replay_as: Some(&replay_path),
                    realtime: plan.realtime,
                    ..Default::default()
                },
            );
            if let Err(e) = outcome {
                eprintln!("[batch] {idx}/{total} run failed: {e}");
                continue;
            }

            let sidecar_path = format!("{replay_path}.json");
            if let Ok(text) = std::fs::read_to_string(&sidecar_path) {
                if text.contains("\"result\":\"victory\"") {
                    wins += 1;
                } else if text.contains("\"result\":\"defeat\"") {
                    losses += 1;
                }
            }
        }
    }

    let decided = wins + losses;
    let winrate = if decided > 0 {
        100.0 * wins as f64 / decided as f64
    } else {
        0.0
    };
    println!("[batch] done: {wins}W-{losses}L ({winrate:.0}% over {decided} decided)");
    Ok(())
}
