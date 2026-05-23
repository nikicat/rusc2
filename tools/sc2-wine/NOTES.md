# SC2 + Battle.net on Linux

Two prefixes, two launch modes:

| Mode | Prefix | Runtime | Use for |
|------|--------|---------|---------|
| `sc2.sh switcher` (default) | `~/.wine-sc2` | system Wine + DXVK | Daily play (offline + online once patched) |
| `sc2.sh bnet`               | `~/.wine-sc2-bnet` | GE-Proton via umu | Patching SC2 only (avoid for normal use) |

## Switcher mode

`SC2Switcher_x64.exe` runs the game directly without Battle.net. Vanilla Wine
11.9 + DXVK on this system is fast and reliable. The catch: SC2 must be on
the current patch version for online login. To update, see below.

## Bnet mode: the patch-update path

Battle.net's CEF launcher is fragile on Wine on this NVIDIA + GNOME Wayland
system. We don't run it for fun — we run it once to let Blizzard's Agent
patch SC2 in place, then go back to switcher mode.

Layers of fix, all required together:

| Symptom (vanilla Wine) | Fix |
|---|---|
| `STATUS_BREAKPOINT (0x80000003)` in libcef at startup | GE-Proton 10-33+ + `WINE_SIMULATE_WRITECOPY=1`. This is Chromium's WRITECOPY assertion; only Wine forks with the `ntdll-WRITECOPY` patchset (wine-staging, GE-Proton) handle it. |
| Install wizard demands re-download of SC2 + Battle.net | `register_sc2.py` injects `s2` + `battle.net` ProductInstall entries (verbatim from the Windows `product.db`) into the prefix's `product.db`. Bootstrapper then hits `STATE_LAUNCH_CLIENT` directly. |
| White Battle.net window under wine-wayland driver | Switch to wine-x11 (XWayland), set `XAUTHORITY` to `$XDG_RUNTIME_DIR/.mutter-Xwaylandauth.*`, enable wine virtual desktop (`HKCU\Software\Wine\Explorer\Desktops`). Virtual desktop sidesteps XWayland's per-window damage/scaling issues that cause "draws only after alt-tab". |
| `Battle.net Helper.exe` pegs CPU on news/store tiles | IFEO fake-debugger trick: `HKLM\...\Image File Execution Options\Battle.net Helper.exe \v Debugger = svchost.exe`. From r1ch.net; helper fails to launch, news tiles stay as a spinner, login/play still work. |
| 10-second click lag + window-not-responding | CEF flags via the wrapper.exe: `--disable-gpu --disable-features=CalculateNativeWinOcclusion,RendererCodeIntegrity --disable-background-networking --disable-quic --disable-renderer-backgrounding`. Also `Battle.net.config` JSON: `HardwareAcceleration=false`, `Sound.Enabled=false`, `Streaming.StreamingEnabled=false`, `GameLaunchWindowBehavior=2`. |
| `CrBrowserMain` blocks on `WSAENETUNREACH` from CEF's IPv6-first connects | `RES_OPTIONS="no-aaaa single-request"` in launcher env — glibc resolver returns IPv4 only. |
| Agent's bundled curl times out on CDN downloads (`cURL error 28`) | `dns_pin.so` LD_PRELOAD shim intercepts `getaddrinfo` and pins Blizzard CDN hostnames to a single empirically-fast IPv4 (`137.221.64.7`). Wine's older curl tries IPs sequentially; DNS round-robin lands it on slow Akamai PoPs that establish TCP but stall on transfer. Pinning to a known-fast PoP makes every download succeed. |

## Files

| File | Purpose |
|---|---|
| `install.sh` | Idempotent setup for the **switcher** prefix (~/.wine-sc2). The bnet prefix was set up by `sc2.sh bnet` itself plus ad-hoc steps; not yet captured here. |
| `sc2.sh` | Two-mode launcher (`switcher` default, `bnet` opt-in). |
| `register_sc2.py` | Copies ProductInstall entries from the Windows `product.db` into a Wine prefix's `product.db`. Honors `WINEPREFIX` and `WIN_PART`. |
| `wrapper.c` / `wrapper.exe` | i686 PE wrapper for `Battle.net.exe` that injects the CEF flags above on the main invocation (children pass through unchanged). |
| `dns_pin.c` / `dns_pin.so` / `dns_pin32.so` | `LD_PRELOAD` shim that pins Blizzard CDN hostnames to fixed IPs. Hardcoded list at the top of `dns_pin.c`. |
| `last-launch.log` | Most recent run's stdout/stderr. Look here first when something breaks. |

## Replay viewing without login

`sc2.sh replay <path>` uses the s2protocol path that pysc2/s2client-api use:
spawn `SC2_x64.exe` with `-listen 127.0.0.1 -port <p>` and send
`RequestStartReplay` over the websocket. SC2 enters replay mode without ever
showing the Battle.net login screen. Implementation: `src/bin/replay.rs`.

Build once: `cargo build --release --bin replay`.

Why this works: the `-listen/-port` flags tell SC2 it's in API-driven mode;
it never opens the human-facing login flow. `RequestStartReplay` triggers
SC2's own version-mismatch handling — it transparently relaunches itself
against the engine that matches the replay (e.g. Base75689 for bot replays
recorded on the headless 4.10 build) and starts playback.

Notes:
- Direct `SC2_x64.exe <replay.SC2Replay>` doesn't work — it crashes with
  "installation damaged: NGDP B96883 != Exe B75689" because the older
  standalone engine refuses to load against the patched install. The
  s2protocol path goes around that check.
- We launch the latest engine (Base96883) and let SC2 do the version switch
  itself; trying to launch the matching engine directly hits the NGDP check.
- The relaunched engine doesn't preserve our `-listen/-port` args — it
  binds the default port 6119 instead, and that port serves only the
  Battle.net Agent protocol (`/sc2api` returns 404). So the websocket goes
  away after `RequestStartReplay`; clean shutdown via `RequestQuit` isn't
  possible from this point on. Instead the launcher uses
  `PR_SET_CHILD_SUBREAPER` so every wine descendant (including the
  relaunched SC2) reparents to it, polls `/proc/<self>/task/<tid>/children`
  for `SC2_x64.exe` to detect window-close, and runs `wineserver -k` on
  Ctrl+C to tear the prefix down (Windows apps under wine have no signal
  handlers, so `kill SC2_x64.exe` is effectively SIGKILL anyway).

## Patching workflow

1. `./sc2.sh bnet` — launches Battle.net via Proton + all the workarounds.
2. Log in (slow to render but the input event loop works — type blind if needed; alt+tab to force a repaint).
3. Click `Update` on the SC2 tile, leave it running until the update finishes (Agent downloads to `/run/media/nb/E/Games/StarCraft II/`).
4. Quit Battle.net.
5. From now on, `./sc2.sh` (or `~/bin/sc2`) → switcher mode → fast, no Battle.net.
