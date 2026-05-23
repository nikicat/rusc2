# rusc2

A Zerg bot for StarCraft II built on [rust-sc2](https://github.com/UltraMachine/rust-sc2),
with a batch runner and per-game metrics for fast iteration.

## Build

```sh
cargo build --release --bin rusc2     # bot + batch runner
cargo build --release --bin replay    # standalone replay viewer (Wine)
```

## Running games

```sh
./target/release/rusc2 [flags]
```

| flag | default | meaning |
|---|---|---|
| `--games-per-cell N`, `-n N` | 1 | games per (race × map) cell |
| `--races zerg,terran,protoss,random` | `random` | opponent races |
| `--maps AcropolisLE,ThunderbirdLE,...` | `AcropolisLE` | maps to rotate through |
| `--difficulty hard`, `-d hard` | `hard` | built-in AI difficulty |
| `--realtime` | off | run at real-time game speed (otherwise as fast as possible) |

Total games run = `games-per-cell × len(races) × len(maps)`. Each game
saves a replay under `replays/` plus a sidecar JSON with the result and
live metrics (see schema below).

Examples:

```sh
# Single quick game vs a VeryEasy AI
./target/release/rusc2 -n 1 --races zerg -d veryeasy

# 3 games per (race × map), 4 races × 3 maps = 36 games vs Hard
./target/release/rusc2 -n 3 \
  --races zerg,terran,protoss,random \
  --maps AcropolisLE,ThunderbirdLE,DiscoBloodbathLE \
  -d hard
```

## Reading results

```sh
tools/batch_report.py                # aggregate every sidecar in replays/
tools/batch_report.py --last 20      # only the 20 most recent
tools/batch_report.py --sha de67309  # only games from a specific commit

tools/replay_summary.py replays/foo.SC2Replay  # build order + units + score
```

The batch report breaks games down by opponent race, map, git_sha, and
race × map cell — winrate, mean game length, supply-block seconds,
inject uptime, and mean idle larvas per loop.

## Project layout

```
src/
  lib.rs       module index + LOOPS_PER_SECOND
  main.rs      thin entry — parse CLI, run_batch
  cli.rs       arg parsing, Race/Difficulty helpers
  batch.rs     per-game loop, replay naming, W/L tally
  bot.rs       Rusc2Bot + Player impl + strategy methods
  metrics.rs   Metrics, Snapshot, computed accessors
  sidecar.rs   Sidecar struct + JSON writer
  bin/
    replay.rs  standalone replay viewer (Wine + websocket)
tools/
  batch_report.py   aggregate sidecar JSONs into a markdown report
  replay_summary.py per-replay build order / production / score
  sc2-wine/         Wine launcher for the SC2 client (replay viewer)
```

The crate exposes a library (`rusc2::Cli`, `rusc2::Rusc2Bot`, `rusc2::run_batch`)
plus the `rusc2` binary, so future entry points (ladder runner, tests, A/B
harness) can `use rusc2::*` without duplicating bot code.

## Sidecar JSON schema

Each game writes `replays/<replay>.SC2Replay.json` next to its replay:

```jsonc
{
  "schema": 1,
  "ts": 1779559347,          // unix seconds at game start
  "game_index": 1,           // 1-based index within the batch
  "git_sha": "de67309",      // git rev-parse --short HEAD
  "map": "AcropolisLE",
  "difficulty": "veryeasy",
  "opponent_race": "zerg",
  "actual_enemy_race": null, // resolved race when opponent was "random"
  "result": "victory",       // victory | defeat | tie | undecided
  "replay": "replays/...SC2Replay",
  "final_loop": 11774,
  "final_seconds": 525.6,
  "metrics": {
    "supply_block_loops": 5907,
    "supply_block_seconds": 263.7,   // time at supply_left==0 (and !maxed)
    "idle_larva_loop_sum": 81043,    // sum of larva-count per loop
    "idle_larva_per_loop": 6.883,    // mean unspent larvas
    "inject_uptime_mean": 0.598,     // fraction of hatch-loops with inject buff
    "hatcheries": 12                 // distinct hatch tags seen
  },
  "snapshots": [
    {"loop": 224, "t": 10.0, "minerals": 50, "vespene": 0,
     "supply_used": 12, "supply_cap": 14, "workers": 12,
     "army_supply": 0, "larvas": 3},
    /* ...one every ~10s of game time */
  ]
}
```

`schema` is bumped if a field is renamed or removed; new fields are
additive and don't require a bump. `batch_report.py` reads `metrics.*`
by name and tolerates missing fields.
