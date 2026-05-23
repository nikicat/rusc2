#!/usr/bin/env bash
# Idempotent setup of a Wine prefix that runs the user's existing Windows
# StarCraft II install (on the NTFS partition mounted at /run/media/nb/E)
# without going through Battle.net's download wizard.
#
# Strategy:
#   1. Bootstrap a fresh ~/.wine-sc2 prefix (Win10, DXVK from setup_dxvk).
#   2. Map dosdevices/e: -> /run/media/nb/E  (so install_path "E:/Games/..." resolves).
#   3. Symlink the Windows install's Battle.net launcher dir into the prefix at
#      "C:\Program Files (x86)\Battle.net" — but replace its Battle.net.exe with
#      our wrapper (./wrapper.exe) that injects --disable-gpu to dodge a CEF
#      debug-assert crash from missing-EDID under Wine on this NVIDIA setup.
#   4. Inject "s2" + "battle.net" ProductInstall entries (verbatim) from the
#      Windows Battle.net Agent product.db into the wine prefix's product.db
#      (see register_sc2.py). The bootstrapper now hits STATE_LAUNCH_CLIENT
#      directly, skipping the install wizard.

set -euo pipefail

cd "$(dirname "$(readlink -f "$0")")"
HERE=$PWD

PREFIX="${WINEPREFIX:-$HOME/.wine-sc2}"
WIN_PART="${WIN_PART:-/run/media/nb/448E57A68E578EF4}"
NTFS_E="${NTFS_E:-/run/media/nb/E}"
BNET_WIN_DIR="$WIN_PART/Program Files (x86)/Battle.net"
PRODUCT_DB_WIN="$WIN_PART/ProgramData/Battle.net/Agent/product.db"

step() { printf "\n== %s ==\n" "$*"; }

# --- 1. Prefix bootstrap ---
step "Bootstrapping wine prefix at $PREFIX"
mkdir -p "$PREFIX"
WINEPREFIX="$PREFIX" WINEARCH=win64 wineboot -i >/dev/null 2>&1
WINEPREFIX="$PREFIX" wine reg add 'HKCU\Software\Wine' /v Version /t REG_SZ /d win10 /f >/dev/null 2>&1
WINEPREFIX="$PREFIX" wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /t REG_SZ /d 'wayland,x11' /f >/dev/null 2>&1
WINEPREFIX="$PREFIX" wineserver -w

# --- 2. Drive mapping ---
step "Mapping dosdevices/e: -> $NTFS_E"
ln -sfn "$NTFS_E" "$PREFIX/dosdevices/e:"

# --- 3. DXVK (symlinks; setup_dxvk is idempotent if rerun) ---
step "Installing DXVK"
if [[ ! -L "$PREFIX/drive_c/windows/system32/d3d11.dll" ]] || \
   ! readlink "$PREFIX/drive_c/windows/system32/d3d11.dll" | grep -q dxvk; then
    WINEPREFIX="$PREFIX" setup_dxvk install --symlink >/dev/null
fi

# --- 4. Battle.net dir with wrapper override ---
step "Setting up Battle.net dir with --disable-gpu wrapper"
[[ -f "$HERE/wrapper.exe" ]] || {
    echo "wrapper.exe missing — build it:"
    echo "  i686-w64-mingw32-gcc -municode -mwindows -O2 -o wrapper.exe wrapper.c"
    exit 1
}
[[ -d "$BNET_WIN_DIR" ]] || { echo "Windows Battle.net dir not found at $BNET_WIN_DIR"; exit 1; }

BNET_DST="$PREFIX/drive_c/Program Files (x86)/Battle.net"
# Remove prior symlink/dir, rebuild as real dir of symlinks + wrapper.
if [[ -L "$BNET_DST" ]]; then rm -f "$BNET_DST"; fi
if [[ -d "$BNET_DST" && ! -L "$BNET_DST" ]]; then rm -rf "$BNET_DST"; fi
mkdir -p "$BNET_DST"
shopt -s dotglob
for entry in "$BNET_WIN_DIR"/*; do
    name=$(basename "$entry")
    if [[ "$name" == "Battle.net.exe" ]]; then
        ln -sfn "$entry" "$BNET_DST/Battle.net.real.exe"
        cp -f "$HERE/wrapper.exe" "$BNET_DST/Battle.net.exe"
    else
        ln -sfn "$entry" "$BNET_DST/$name"
    fi
done
shopt -u dotglob

# --- 5. product.db ---
step "Registering s2 + battle.net in prefix product.db"
WINE_DB="$PREFIX/drive_c/ProgramData/Battle.net/Agent/product.db"
if [[ ! -f "$WINE_DB" ]]; then
    echo "Prefix product.db not found — run \"StarCraft II.exe\" once so the Agent installs, then re-run install.sh."
    echo "Or just continue; register_sc2.py will be a no-op until then."
fi
WIN_PART="$WIN_PART" python3 "$HERE/register_sc2.py" || true

step "Done. Launch via:  $HERE/sc2.sh"
