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
| `--strategy NAME`, `-s NAME` | `zerg_rush` | loads `configs/strategies/<NAME>.toml` |
| `--batch PATH`, `-b PATH` | — | run a campaign described in a TOML batch file |
| `--realtime` | off | run at real-time game speed (otherwise as fast as possible) |

Total games run = `games-per-cell × len(races) × len(maps)`. Each game
saves a replay under `replays/` plus a sidecar JSON with the result and
live metrics (see schema below).

When `--batch` is used, the batch file's `[[run]]` entries replace the
ad-hoc `--races / --maps / --difficulty / --strategy` flags; `--realtime`
still applies if the batch file doesn't set it.

Examples:

```sh
# Single quick game vs a VeryEasy AI
./target/release/rusc2 -n 1 --races zerg -d veryeasy

# 3 games per (race × map), 4 races × 3 maps = 36 games vs Hard
./target/release/rusc2 -n 3 \
  --races zerg,terran,protoss,random \
  --maps AcropolisLE,ThunderbirdLE,DiscoBloodbathLE \
  -d hard

# Drive a pre-defined campaign
./target/release/rusc2 --batch configs/batches/baseline.toml
```

## Configs

```
configs/
  strategies/
    zerg_rush.toml    # bot tunables: worker cap, gas counts, supply margin...
  batches/
    baseline.toml     # ladder vs Hard, 3 races × 3 maps × 3 games
```

A **strategy** is a named set of scalar tunables the bot reads at runtime.
Fields are forward-compatible — omit any field and the bot falls back to a
sensible default. To try a variant, copy `zerg_rush.toml` and run
`rusc2 -s <new_name>`. The strategy name is written into each game's
sidecar JSON so `batch_report.py` can A/B them.

A **batch** is a list of `[[run]]` entries (races × maps × games), each
optionally overriding the batch-level `strategy` / `difficulty`. One
campaign file → one `rusc2 --batch path.toml` invocation.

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
  batch.rs     plan expansion + per-game loop
  bot.rs       Rusc2Bot + Player impl + strategy methods
  config.rs    StrategyConfig / BatchConfig (serde + toml)
  metrics.rs   Metrics, Snapshot, computed accessors
  sidecar.rs   Sidecar struct + JSON writer
  bin/
    replay.rs  standalone replay viewer (Wine + websocket)
configs/
  strategies/  bot tunable presets
  batches/     campaign descriptions
docs/
  BUGS.md      known bugs / improvements with severity + location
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
  "strategy": "zerg_rush",   // name from configs/strategies/<NAME>.toml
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
