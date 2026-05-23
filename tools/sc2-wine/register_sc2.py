#!/usr/bin/env python3
"""Copy specified ProductInstall entries from the Windows product.db
into the Wine prefix's product.db. Idempotent.
"""
import os, shutil, pathlib, sys

_WIN_PART = pathlib.Path(os.environ.get("WIN_PART", "/run/media/nb/448E57A68E578EF4"))
_PREFIX   = pathlib.Path(os.environ.get("WINEPREFIX", str(pathlib.Path.home() / ".wine-sc2")))

WIN_DB  = _WIN_PART / "ProgramData/Battle.net/Agent/product.db"
WINE_DB = _PREFIX   / "drive_c/ProgramData/Battle.net/Agent/product.db"

UIDS_TO_COPY = [b"s2", b"battle.net"]


def dv(buf, p):
    r, s = 0, 0
    while True:
        b = buf[p]; p += 1
        r |= (b & 0x7f) << s
        if not (b & 0x80): return r, p
        s += 7

def parse(buf):
    out, p = [], 0
    while p < len(buf):
        ts = p; tag, p = dv(buf, p); f, wt = tag >> 3, tag & 7
        if wt == 0:
            v, p = dv(buf, p); out.append((f, wt, v, buf[ts:p]))
        elif wt == 1:
            v = buf[p:p+8]; p += 8; out.append((f, wt, v, buf[ts:p]))
        elif wt == 2:
            ln, p = dv(buf, p); v = buf[p:p+ln]; p += ln; out.append((f, wt, v, buf[ts:p]))
        elif wt == 5:
            v = buf[p:p+4]; p += 4; out.append((f, wt, v, buf[ts:p]))
        else:
            raise ValueError(f"wire type {wt}")
    return out


def entry_uid(val):
    return next((v for ff, ww, v, _ in parse(val) if ff == 1 and ww == 2), None)


def main():
    win_raw  = WIN_DB.read_bytes()
    wine_raw = WINE_DB.read_bytes()

    # Index Windows entries by uid
    win_entries = {}
    for f, wt, val, raw in parse(win_raw):
        if f == 1 and wt == 2:
            uid = entry_uid(val)
            if uid: win_entries[uid] = raw

    missing = [u for u in UIDS_TO_COPY if u not in win_entries]
    if missing:
        sys.exit(f"ERROR: missing from Windows db: {missing}")

    # Find which uids the wine db already has
    have = set()
    agent_anchor = None
    for i, (f, wt, val, raw) in enumerate(parse(wine_raw)):
        if f == 1 and wt == 2:
            uid = entry_uid(val)
            if uid: have.add(uid)
            if uid == b"agent": agent_anchor = i

    to_add = [u for u in UIDS_TO_COPY if u not in have]
    if not to_add:
        print(f"Already present: {[u.decode() for u in UIDS_TO_COPY]}; nothing to do.")
        return
    if agent_anchor is None:
        sys.exit("ERROR: no 'agent' entry in wine db to anchor insertion")

    backup = WINE_DB.with_suffix(".db.bak")
    if not backup.exists():
        shutil.copy2(WINE_DB, backup); print(f"backup -> {backup}")

    out = bytearray()
    for i, (f, wt, val, raw) in enumerate(parse(wine_raw)):
        out += raw
        if i == agent_anchor:
            for uid in to_add:
                out += win_entries[uid]
                print(f"  inserted entry: {uid.decode()}")
    WINE_DB.write_bytes(bytes(out))
    parse(bytes(out))  # verify
    final_uids = [entry_uid(val).decode() for f, wt, val, _ in parse(bytes(out)) if f == 1 and wt == 2]
    print(f"wrote {len(out)} bytes; uids now: {final_uids}")

main()
