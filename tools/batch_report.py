#!/usr/bin/env python3
"""Aggregate rusc2 sidecar JSONs into a winrate + macro-metrics report.

The bot writes a `<replay>.SC2Replay.json` file at game end (see
src/sidecar.rs, schema 1). This script walks them, groups by git_sha
and (race, map), and prints a markdown table per group.

Examples:
  tools/batch_report.py                 # all sidecars under replays/
  tools/batch_report.py --last 10       # only the 10 most recent
  tools/batch_report.py --sha de67309   # only that commit's runs
"""

from __future__ import annotations

import argparse
import json
import statistics
from collections import defaultdict
from pathlib import Path
from typing import Iterable


def load_sidecars(root: Path) -> list[dict]:
    sidecars = []
    for p in sorted(root.glob("*.SC2Replay.json")):
        try:
            sidecars.append(json.loads(p.read_text()))
        except json.JSONDecodeError as e:
            print(f"warning: {p.name}: {e}")
    return sidecars


def filter_sidecars(
    sidecars: list[dict],
    sha: str | None,
    last: int | None,
) -> list[dict]:
    out = sidecars
    if sha:
        out = [s for s in out if s.get("git_sha", "").startswith(sha)]
    if last:
        out = sorted(out, key=lambda s: s.get("ts", 0))[-last:]
    return out


def mean(xs: Iterable[float]) -> float:
    xs = list(xs)
    return statistics.fmean(xs) if xs else 0.0


def fmt_winrate(wins: int, losses: int) -> str:
    decided = wins + losses
    if decided == 0:
        return "—"
    return f"{100 * wins / decided:.0f}% ({wins}-{losses})"


def aggregate_by(
    sidecars: list[dict],
    key_fn,
    key_label: str,
) -> list[tuple]:
    """Return rows of (key, wins, losses, mean_seconds, mean_block, mean_inject, mean_idle, n)."""
    groups: dict = defaultdict(list)
    for s in sidecars:
        groups[key_fn(s)].append(s)
    rows = []
    for key, items in sorted(groups.items()):
        wins = sum(1 for i in items if i.get("result") == "victory")
        losses = sum(1 for i in items if i.get("result") == "defeat")
        ms = [i.get("metrics", {}) for i in items]
        rows.append(
            (
                key,
                wins,
                losses,
                mean(i.get("final_seconds", 0.0) for i in items),
                mean(m.get("supply_block_seconds", 0.0) for m in ms),
                mean(m.get("inject_uptime_mean", 0.0) for m in ms),
                mean(m.get("idle_larva_per_loop", 0.0) for m in ms),
                len(items),
            )
        )
    return rows


def print_table(title: str, key_label: str, rows: list[tuple]) -> None:
    if not rows:
        return
    print(f"\n### {title}\n")
    print(f"| {key_label} | n | winrate | mean len | supply-block s | inject up | idle larvas |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for key, wins, losses, secs, block, inject, idle, n in rows:
        mins = int(secs // 60)
        rem = int(secs % 60)
        print(
            f"| {key} | {n} | {fmt_winrate(wins, losses)} | {mins}:{rem:02d} "
            f"| {block:.1f} | {inject*100:.0f}% | {idle:.2f} |"
        )


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("replays"))
    parser.add_argument("--sha", help="filter by git_sha prefix")
    parser.add_argument("--last", type=int, help="only the N most recent games")
    args = parser.parse_args()

    sidecars = filter_sidecars(load_sidecars(args.root), args.sha, args.last)
    if not sidecars:
        print(f"no sidecars matched (root={args.root})")
        return

    print(f"# rusc2 batch report — {len(sidecars)} games")
    shas = sorted({s.get("git_sha", "?") for s in sidecars})
    print(f"\n_commits_: {', '.join(shas)}")

    print_table(
        "By opponent race",
        "race",
        aggregate_by(sidecars, lambda s: s.get("opponent_race", "?"), "race"),
    )
    print_table(
        "By map",
        "map",
        aggregate_by(sidecars, lambda s: s.get("map", "?"), "map"),
    )
    print_table(
        "By git_sha",
        "sha",
        aggregate_by(sidecars, lambda s: s.get("git_sha", "?"), "sha"),
    )
    print_table(
        "By (race × map)",
        "race × map",
        aggregate_by(
            sidecars,
            lambda s: f"{s.get('opponent_race', '?')} on {s.get('map', '?')}",
            "race × map",
        ),
    )


if __name__ == "__main__":
    main()
