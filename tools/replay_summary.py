#!/usr/bin/env -S uv run --with s2protocol --with mpyq python3
"""Summarize an SC2 replay: build order, production totals, final score.

Works on bot-vs-AI replays from the headless 4.10 build (which crash
sc2reader/spawningtool because they lack Battle.net cache handles).
"""

import argparse
import importlib
import importlib.util
import sys
import types
from collections import Counter
from pathlib import Path

# Shim `imp` for s2protocol on Python >= 3.12
_imp = types.ModuleType("imp")
_imp.find_module = lambda n, p: (
    None,
    importlib.util.find_spec(f"s2protocol.versions.{n}").origin,
    None,
)
_imp.load_module = lambda n, *a: importlib.import_module(f"s2protocol.versions.{n}")
sys.modules["imp"] = _imp

import mpyq  # noqa: E402
from s2protocol import versions  # noqa: E402

LOOPS_PER_SECOND = 22.4  # Faster game speed
SKIP_UNITS = {"Larva", "Egg", "BroodlingEscort"}


def decode(value):
    return value.decode() if isinstance(value, bytes) else value


def load_tracker(path: Path):
    archive = mpyq.MPQArchive(str(path))
    header = versions.latest().decode_replay_header(
        archive.header["user_data_header"]["content"]
    )
    build = header["m_version"]["m_baseBuild"]
    proto = versions.build(build)
    events = list(
        proto.decode_replay_tracker_events(archive.read_file("replay.tracker.events"))
    )
    return build, events


def fmt_time(gameloop: int) -> str:
    s = int(gameloop / LOOPS_PER_SECOND)
    return f"{s // 60}:{s % 60:02}"


def summarize(path: Path, pid: int = 1) -> None:
    build, events = load_tracker(path)
    print(f"=== {path.name} ===")
    print(f"engine build: {build}")

    born_or_init = (
        "NNet.Replay.Tracker.SUnitBornEvent",
        "NNet.Replay.Tracker.SUnitInitEvent",
    )

    # Build order: first occurrence of each non-trivial unit/building
    seen: set[str] = set()
    print(f"\n--- Build order (player {pid}) ---")
    for e in events:
        if e["_event"] not in born_or_init:
            continue
        if e.get("m_controlPlayerId") != pid:
            continue
        unit = decode(e["m_unitTypeName"])
        if unit in SKIP_UNITS or unit in seen or unit.startswith("Beacon"):
            continue
        seen.add(unit)
        print(f"  {fmt_time(e['_gameloop']):>5}  {unit}")

    # Aggregate production. SUnitDiedEvent doesn't carry an owner — look up
    # the owner via the (unitTagIndex, unitTagRecycle) pair from the born event.
    prod: Counter[str] = Counter()
    owner_of: dict[tuple[int, int], int] = {}
    unit_of: dict[tuple[int, int], str] = {}
    deaths_by_unit: Counter[str] = Counter()
    for e in events:
        if e["_event"] == "NNet.Replay.Tracker.SUnitBornEvent":
            unit = decode(e["m_unitTypeName"])
            if unit in SKIP_UNITS or unit.startswith("Beacon"):
                continue
            key = (e["m_unitTagIndex"], e["m_unitTagRecycle"])
            owner_of[key] = e["m_controlPlayerId"]
            unit_of[key] = unit
            if e["m_controlPlayerId"] == pid:
                prod[unit] += 1
        elif e["_event"] == "NNet.Replay.Tracker.SUnitDiedEvent":
            key = (e["m_unitTagIndex"], e["m_unitTagRecycle"])
            if owner_of.get(key) == pid:
                deaths_by_unit[unit_of.get(key, "?")] += 1

    print(f"\n--- Units produced (player {pid}) ---")
    for unit, count in prod.most_common():
        died = deaths_by_unit.get(unit, 0)
        died_str = f" ({died} died)" if died else ""
        print(f"  {count:>4} {unit}{died_str}")

    # Final stats for all players
    stats = [
        e
        for e in events
        if e["_event"] == "NNet.Replay.Tracker.SPlayerStatsEvent"
    ]
    if not stats:
        return
    final_loop = max(e["_gameloop"] for e in stats)
    print(f"\n--- Final stats @ {fmt_time(final_loop)} ---")
    for e in stats:
        if e["_gameloop"] != final_loop:
            continue
        s = e["m_stats"]
        army_value = (
            s["m_scoreValueMineralsUsedActiveForces"]
            + s["m_scoreValueVespeneUsedActiveForces"]
        )
        food_used = s.get("m_scoreValueFoodUsed", "?")
        workers = s["m_scoreValueWorkersActiveCount"]
        print(
            f"  p{e['m_playerId']}: army_value={army_value}"
            f"  food_used={food_used}"
            f"  workers={workers}"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "replay",
        type=Path,
        nargs="?",
        help="Path to .SC2Replay. Defaults to newest in replays/.",
    )
    parser.add_argument(
        "--player",
        "-p",
        type=int,
        default=1,
        help="Player id to focus on (default: 1, our bot).",
    )
    args = parser.parse_args()

    if args.replay is None:
        candidates = sorted(
            Path("replays").glob("*.SC2Replay"), key=lambda p: p.stat().st_mtime
        )
        if not candidates:
            parser.error("no replay given and replays/ is empty")
        args.replay = candidates[-1]

    summarize(args.replay, args.player)


if __name__ == "__main__":
    main()
