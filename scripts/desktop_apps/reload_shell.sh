#!/usr/bin/env bash
#
# reload_shell.sh - BalonixOS Shell & Seat Un-Jammer (Mod+F5)
# Level 3 User-Space Recovery & Ephemeral Seat-Release
# Architected per Chief Technical Fellow (Der Weise / Argon)
#

set -euo pipefail

# 1. Seat & Grab Release (Sofortige Befreiung blockierter Zeiger/Mikros/Screen-Tools)
# Verhindert, dass hängende Snipping-Tools oder Diktate den Desktop einfrieren
killall -q slurp hyprpicker arecord whisper-cli 2>/dev/null || true
rm -f /tmp/balonix_dictate*.flag 2>/dev/null || true

# 2. Reset / restart brightness daemon cleanly (avoid racing systemd vs Astal)
RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$UID}"
SOCK_FILE="$RUNTIME_DIR/balonix_brightness.sock"

if command -v systemctl &>/dev/null && systemctl --user cat balonix-brightness-daemon &>/dev/null; then
    systemctl --user restart balonix-brightness-daemon 2>/dev/null || true
else
    pkill -f "brightness_daemon.py" 2>/dev/null || true
    rm -f "$SOCK_FILE"
fi

if command -v systemctl &>/dev/null && systemctl --user is-active balonix-event-daemon &>/dev/null; then
    systemctl --user restart balonix-event-daemon 2>/dev/null || true
fi

# 2b. Balo Orchestrator & Plan 9 Daemons sauber recovern (wie GPU-Reset auf Mod+F5)
if command -v systemctl &>/dev/null; then
    for svc in balonix-harness balo-plumber balo-venti; do
        if systemctl --user cat "$svc" &>/dev/null; then
            systemctl --user restart --no-block "$svc" 2>/dev/null || true
        fi
    done
    # balo-factotum hält Schlüssel im RAM: nur bei Ausfall/Crash neu starten
    if systemctl --user cat balo-factotum &>/dev/null && ! systemctl --user is-active --quiet balo-factotum; then
        systemctl --user start --no-block balo-factotum 2>/dev/null || true
    fi
    # Embedding-Server nur bei Fehler/Absturz neu starten (spart unnötiges Modell-Neuladen)
    if systemctl --user cat balonix-embed-server &>/dev/null && systemctl --user is-failed --quiet balonix-embed-server; then
        systemctl --user restart --no-block balonix-embed-server 2>/dev/null || true
    fi
fi

# 3. Astal / AGS Desktop Shell sanft beenden (SIGTERM für Layer-Shell Deregistrierung)
if command -v astal >/dev/null 2>&1; then
    astal -i balonix-shell -q 2>/dev/null || true
elif [ -x /run/current-system/sw/bin/astal ]; then
    /run/current-system/sw/bin/astal -i balonix-shell -q 2>/dev/null || true
fi

pkill -TERM -f "ags.js" 2>/dev/null || true
pkill -TERM -f "astal/bundle.js" 2>/dev/null || true
pkill -TERM -f "astal/app.ts" 2>/dev/null || true

# Bis zu 300ms warten, damit Niri alle Wayland Layer-Surfaces sauber deregistriert
for _ in {1..6}; do
    pgrep -f "ags.js" >/dev/null 2>&1 || break
    sleep 0.05
done
pkill -KILL -f "ags.js" 2>/dev/null || true

# 4. Event-basiertes Reload-Signal für Astal setzen (kein blindes sleep!)
mkdir -p "$RUNTIME_DIR/balonix"
touch "$RUNTIME_DIR/balonix/shell_reloaded.flag"

# 5. Spawnen via Niri IPC (als Kindprozess des Compositors mit sauberem Wayland-Scope)
if command -v niri >/dev/null 2>&1; then
    niri msg action spawn -- "$HOME/balonixOS/configs/astal/astal-env.sh" run
else
    nohup "$HOME/balonixOS/configs/astal/astal-env.sh" run >/dev/null 2>&1 &
fi
