#!/usr/bin/env bash
# Launch StarCraft II via Wine.
#
# Modes:
#   default ("switcher") — run SC2Switcher_x64.exe directly, no Battle.net.
#                          Offline/AI/replays only; no ladder/multiplayer.
#                          Works on vanilla Wine — no CEF WRITECOPY issue.
#   bnet                 — go through Battle.net (StarCraft II.exe -> Agent -> Battle.net.exe).
#                          Needs wine-staging or GE-Proton; vanilla Wine crashes in CEF.
set -euo pipefail

export WINEPREFIX="${WINEPREFIX:-$HOME/.wine-sc2}"
export WINEARCH=win64
export WINEDEBUG="${WINEDEBUG:-fixme-all,err-all,-all}"
export WINEESYNC=1 WINEFSYNC=1
# Ensure a display target exists regardless of where this is launched from
# (e.g., a headless ssh/claude session inherits no DISPLAY/WAYLAND_DISPLAY).
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
if [[ -z "${WAYLAND_DISPLAY:-}" && -S "$XDG_RUNTIME_DIR/wayland-0" ]]; then
    export WAYLAND_DISPLAY=wayland-0
fi
export DISPLAY="${DISPLAY:-:0}"

SC2_DIR="$WINEPREFIX/dosdevices/e:/Games/StarCraft II"
if [[ ! -e "$SC2_DIR/StarCraft II.exe" ]]; then
    echo "sc2: install not found at $SC2_DIR  (run install.sh first?)" >&2
    exit 1
fi

MODE="${1:-switcher}"
# If the only arg is a .SC2Replay path, jump into replay mode automatically.
if [[ -z "${2:-}" && "$MODE" == *.SC2Replay && -f "$MODE" ]]; then
    REPLAY="$MODE"; MODE=replay
fi

case "$MODE" in
    switcher)
        # SC2Switcher_x64.exe is the per-version selector; with no args it picks
        # the newest installed Base*/SC2_x64.exe and launches it with the right
        # context (data paths, locale) — bypassing Battle.net entirely.
        cd "$SC2_DIR/Support64"
        exec wine start /unix "$SC2_DIR/Support64/SC2Switcher_x64.exe"
        ;;
    replay)
        # Open a .SC2Replay file WITHOUT showing Battle.net's login screen.
        # We spawn SC2_x64.exe with the s2protocol websocket flags
        # (-listen/-port) and send RequestStartReplay over the socket — the
        # same mechanism pysc2/s2client-api uses. SC2 then self-relaunches
        # to the engine version matching the replay, no UI prompts.
        # Implementation: target/release/replay (src/bin/replay.rs).
        : "${REPLAY:=${2:-}}"
        if [[ ! -f "$REPLAY" ]]; then
            echo "usage: $0 replay <path/to/file.SC2Replay>" >&2; exit 2
        fi
        BIN=/home/nb/src/rusc2/target/release/replay
        if [[ ! -x "$BIN" ]]; then
            echo "sc2: $BIN missing — build it:" >&2
            echo "    cd /home/nb/src/rusc2 && cargo build --release --bin replay" >&2
            exit 1
        fi
        exec "$BIN" "$REPLAY"
        ;;
    bnet)
        # Battle.net via umu-run + GE-Proton (separate prefix, X11/XWayland).
        # Works as of 2026-05-23 but rendering is software-only and laggy in
        # practice — see NOTES.md. Useful only as a one-shot to patch the
        # game; daily play should use the 'switcher' mode above.
        export WINEPREFIX="$HOME/.wine-sc2-bnet"
        SC2_DIR="$WINEPREFIX/dosdevices/e:/Games/StarCraft II"
        : "${PROTONPATH:=$HOME/.local/share/Steam/compatibilitytools.d/GE-Proton10-34}"
        if [[ ! -d "$PROTONPATH" ]]; then
            echo "sc2: GE-Proton not found at $PROTONPATH" >&2
            exit 1
        fi
        export PROTONPATH GAMEID=umu-battlenet
        export WINE_SIMULATE_WRITECOPY=1
        # CEF on Wayland-native fails to allocate a window surface (white window).
        # Force XWayland; auto-detect mutter's XAUTHORITY file.
        unset WAYLAND_DISPLAY
        export SDL_VIDEODRIVER=x11
        export DISPLAY="${DISPLAY:-:0}"
        if [[ -z "${XAUTHORITY:-}" ]]; then
            XAUTH=$(ls -t "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.* 2>/dev/null | head -1)
            [[ -n "$XAUTH" ]] && export XAUTHORITY="$XAUTH"
        fi
        # This network has no global IPv6 route — CEF's happy-eyeballs tries
        # IPv6 first, hangs on WSAENETUNREACH, blocks the browser-main thread.
        # Skip AAAA lookups via glibc resolver options so CEF only sees IPv4.
        export RES_OPTIONS="${RES_OPTIONS:-no-aaaa single-request}"
        # LD_PRELOAD shim: force Blizzard CDN hosts to specific IPv4 addresses.
        # Wine's bundled curl tries IPs sequentially; if DNS round-robins it
        # onto a slow-from-here Akamai PoP (e.g. 137.221.64.2 stalls with 21s
        # RTT and retransmits) downloads time out. Pinning to 137.221.64.7
        # (empirically fast from this host) bypasses that.
        HERE="$(dirname "$(readlink -f "$0")")"
        if [[ -f "$HERE/dns_pin.so" && -f "$HERE/dns_pin32.so" ]]; then
            export LD_PRELOAD="$HERE/dns_pin.so:$HERE/dns_pin32.so${LD_PRELOAD:+:$LD_PRELOAD}"
        fi
        cd "$SC2_DIR"
        exec umu-run "$SC2_DIR/StarCraft II.exe"
        ;;
    *)
        echo "usage: $0 [switcher|bnet]" >&2
        exit 2
        ;;
esac
