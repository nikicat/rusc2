# rusc2 — Bug & improvement list

Live catalogue of known issues. Severity:

- **🔴 critical** — costs games regularly, fix first
- **🟡 important** — measurable cost, fix soon
- **🟢 polish** — small wins, low risk, do whenever

Each entry: `(severity) Title — symptom (where measured) @ location :: fix idea`.

When fixing, run `tools/batch_report.py --sha <before>` and `--sha <after>` to
confirm the metric moved.

## Macro

🔴 **Severe supply blocks**
Supply blocked 264s / 525s game (smoke test, sidecar `metrics.supply_block_seconds`).
@ `src/bot.rs::order_units` overlord trigger.
Trigger is `supply_left < 3 && ordered_count == 0` — with many hatches injecting,
supply consumption outruns a single queued overlord.
**Fix:** scale margin by injecting-hatch count (~4·hatches); allow multiple
overlords in flight (`ordered_count < ceil(hatches/2)` or similar).

🔴 **Inject uptime ~60%** — target ≥90%
sidecar `metrics.inject_uptime_mean`.
@ `src/bot.rs::order_units` queen training.
Queens only train from `townhalls.first()`. Distant hatches wait for a
queen to walk from the main and miss inject cycles.
**Fix:** train each queen from its closest queen-less townhall.

🟡 **Queens not replaced if killed**
@ `src/bot.rs::order_units` — `counter().all().count(queen) < townhalls.len()`
uses lifetime count, not alive count. Once a queen dies, the dead one still
counts, and no replacement is queued.
**Fix:** use `units.my.units.of_type(Queen).len()` as the alive count.

🟡 **6.88 idle larvas / loop** — production capacity wasted.
sidecar `metrics.idle_larva_per_loop`. Caused by upstream bottlenecks
(supply block, gas shortage for higher-tech units). Should drop as the
two bugs above are fixed.

🟡 **Over-expanding without army**
@ `src/bot.rs::build` — any spare 75 minerals + `can_afford(Hatchery)` →
build hatch, no cap. Late-game floods the map with unsaturated bases.
**Fix:** cap hatches at e.g. `min(workers / 14 + 1, 4)` early, lift later.

## Tech & economy

🔴 **Gas fully abandoned after speed**
@ `src/bot.rs::distribute_workers` — `target_gas_workers = 0` once speed
researched. We can never tech to Lair, Roach Warren, Overseers, etc.
**Fix:** keep saturating gas (≥1 extractor at 3 workers) so the next
strategy step (Lair → roaches/overseers) is reachable.

🟡 **Only one extractor ever built**
@ `src/bot.rs::build` — `counter().all().count(Extractor) == 0` gate.
With multiple hatches and a tech path, we need ≥2 extractors.
**Fix:** scale extractor count with hatcheries that have available
geysers.

🟡 **No tech beyond Zergling speed**
The only `UpgradeId` we research. No Lair, no Roach Warren, no carapace.
Caps the bot to a 4-minute timing. Already on the roadmap (see README
"next iteration") but documenting as a strategy bug.

## Combat & scouting

🔴 **No anti-air**
`execute_micro` targets `enemy.all.ground()` or filters out flying. Bot
loses cleanly to Banshee, Void Ray, Mutalisk, Phoenix.
**Fix:** introduce Queens-as-anti-air, then Hydras (requires tech).

🟡 **Yolo attack on speed completion**
@ `src/bot.rs::execute_micro` — switches from "defensive" to "attack
enemy_start" purely on `speed_upgrade_progress >= 0.8`. No army-size
threshold; a small ling count walks into a wall and dies.
**Fix:** require `army_supply ≥ N` AND speed ready before committing.

🟡 **No scouting**
No overlord/ling sent to detect cheese, expansions, tech choices. Bot
fights blind.
**Fix:** send first overlord to enemy natural; send a scout ling at ~1:30.

🟡 **No detection**
No Overseers, no Spore Crawlers. Cloaked/burrowed units (Banshee, DT,
infested) walk in unanswered.

🟢 **No creep spread**
Queens only inject. Spreading creep gives tempo, vision, and zergling
speed bonus. Easy free win.
**Fix:** when a queen has 50+ energy and inject is satisfied, drop a
creep tumor towards the enemy.

## Code-level / correctness

🟢 **Dead field in inject_by_hatch**
@ `src/metrics.rs` — tuple `(loops_alive, loops_with_buff, first_seen_loop)` —
third element is never read. Remove or surface it (per-hatch first-seen
time would be useful).

🟢 **Bot speaks of `start_location.towards(start_center, -8.0)`**
@ `src/bot.rs::execute_micro` — negative distance walks ling rally
*away* from map center. Works on Acropolis; may land off-map on other
geometries. Verify on Thunderbird / Disco Bloodbath.

## Tooling

🟢 **No before/after diff in batch_report**
Currently we read by `--sha`. A side-by-side `--compare <sha_a> <sha_b>`
mode would directly show winrate / metric deltas — the natural artifact
of an iteration cycle.

🟢 **Bot params still hardcoded**
Worker cap, gas counts, defense radius, supply margin are all magic
numbers in `bot.rs`. See task #6 — strategy config TOML lifts them out.
