#!/usr/bin/env bash
# ==============================================================================
# Niri Idle Daemon (Swayidle Wrapper)
# Replaces hypridle for Niri sessions to provide stable power management.
# ==============================================================================

set -u

# --- Configuration ---
readonly SUSPEND_CMD="systemctl suspend"
readonly ENV_FILE="$HOME/.config/niri/niri_idle.env"
readonly CAFFEINE_PID_FILE="${BALONIX_CAFFEINE_PID_FILE:-$HOME/.cache/balonix/idle_inhibit.pid}"

if [[ -f "$ENV_FILE" ]]; then
    source "$ENV_FILE"
fi

readonly TIMEOUT_SCREEN_OFF="${TIMEOUT_SCREEN_OFF:-300}"  # Default: 5 minutes
readonly TIMEOUT_SUSPEND="${TIMEOUT_SUSPEND:-1800}"       # Default: 30 minutes

# --- Commands ---
# Niri specific commands for monitor power
readonly MON_OFF="niri msg action power-off-monitors"
readonly MON_ON="niri msg action power-on-monitors"

# --- Caffeine (Coffee-Mode) Guard ---
# Coffee-Mode startet lediglich `systemd-inhibit --what=idle` (logind) und
# schreibt ~/.cache/balonix/idle_inhibit.pid. swayidle kennt keine solchen
# Inhibitoren und würde Monitore/Suspend trotzdem auslösen. Darum prüfen wir
# die PID-Datei selbst, bevor eine Idle-Aktion ausgeführt wird.
caffeine_running() {
    local pid
    [[ -r "$CAFFEINE_PID_FILE" ]] || return 1
    pid="$(<"$CAFFEINE_PID_FILE")"
    [[ "$pid" =~ ^[0-9]+$ ]] || return 1
    kill -0 "$pid" 2>/dev/null
}

# Interner Modus für swayidle: Aktion nur ausführen, wenn Caffeine aus ist.
if [[ "${1:-}" == "--run-if-awake" ]]; then
    shift
    caffeine_running && exit 0
    exec "$@"
fi

# Eigener Pfad, sicher gequotet für swayidles `sh -c`-Kommando-Strings.
readonly SELF_QUOTED="$(printf %q "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")")"

echo "Starting Niri Idle Daemon (swayidle)..."

# Explanation of swayidle arguments:
# -w : Wait for command to finish
# timeout <sec> <cmd> : Run cmd after inactivity
# resume <cmd> : Run cmd when activity resumes
#
# NOTE: Screen locking (`Super+L` / `before-sleep` before suspend & hibernate)
# is handled independently by `balonix-lock-listener.service` (`system/security/lockscreen.nix`),
# so disabling or adjusting idle screen-off timers never weakens sleep security.

exec swayidle -w \
    timeout "$TIMEOUT_SCREEN_OFF" "$SELF_QUOTED --run-if-awake $MON_OFF" \
    resume "$MON_ON" \
    timeout "$TIMEOUT_SUSPEND" "$SELF_QUOTED --run-if-awake $SUSPEND_CMD"
