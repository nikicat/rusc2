use std::time::{SystemTime, UNIX_EPOCH};

use rust_sc2::prelude::*;

use crate::bot::Rusc2Bot;
use crate::cli::{Cli, difficulty_str, race_str};
use crate::sidecar::git_sha;

pub fn run_batch(cli: &Cli) -> SC2Result<()> {
    std::fs::create_dir_all("replays").ok();
    let sha = git_sha();
    let total = cli.total_games();
    let mut idx: u32 = 0;
    let mut wins = 0u32;
    let mut losses = 0u32;

    println!(
        "[batch] {total} games | races={:?} maps={:?} difficulty={} realtime={} sha={}",
        cli.races.iter().map(|r| race_str(*r)).collect::<Vec<_>>(),
        cli.maps,
        difficulty_str(cli.difficulty),
        cli.realtime,
        sha,
    );

    for game_i in 0..cli.games_per_cell {
        for race in &cli.races {
            for map in &cli.maps {
                idx += 1;
                let ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs();
                let replay_path = format!(
                    "replays/rusc2-{ts}-g{game_i}-vs{}-{map}.SC2Replay",
                    race_str(*race),
                );
                println!(
                    "[batch] {idx}/{total} starting: vs {} on {} (replay={replay_path})",
                    race_str(*race),
                    map,
                );

                let mut bot = Rusc2Bot::default();
                bot.set_context(
                    *race,
                    map.clone(),
                    difficulty_str(cli.difficulty).to_string(),
                    replay_path.clone(),
                    sha.clone(),
                    idx,
                    ts,
                );

                let outcome = run_vs_computer(
                    &mut bot,
                    Computer::new(*race, cli.difficulty, None),
                    map,
                    LaunchOptions {
                        save_replay_as: Some(&replay_path),
                        realtime: cli.realtime,
                        ..Default::default()
                    },
                );
                if let Err(e) = outcome {
                    eprintln!("[batch] {idx}/{total} run failed: {e}");
                    continue;
                }

                // The bot's on_end wrote the sidecar with the authoritative result;
                // re-read it for the running tally so we don't double-source.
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
