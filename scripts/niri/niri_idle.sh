#!/usr/bin/env bash
# ==============================================================================
# Niri Idle Daemon (Swayidle Wrapper)
# Replaces hypridle for Niri sessions to provide stable power management.
# ==============================================================================

set -u

# --- Configuration ---
readonly SUSPEND_CMD="systemctl suspend"
readonly ENV_FILE="$HOME/.config/niri/niri_idle.env"

if [[ -f "$ENV_FILE" ]]; then
    source "$ENV_FILE"
fi

# INV-C02: Read BALONIX_CAFFEINE_PID_FILE AFTER sourcing niri_idle.env.
readonly CAFFEINE_PID_FILE="${BALONIX_CAFFEINE_PID_FILE:-$HOME/.cache/balonix/idle_inhibit.pid}"

readonly TIMEOUT_SCREEN_OFF="${TIMEOUT_SCREEN_OFF:-300}"  # Default: 5 minutes
readonly TIMEOUT_SUSPEND="${TIMEOUT_SUSPEND:-1800}"       # Default: 30 minutes

# --- Commands ---
# Niri specific commands for monitor power
readonly MON_OFF="niri msg action power-off-monitors"
readonly MON_ON="niri msg action power-on-monitors"

# --- Caffeine (Coffee-Mode) Guard ---
# Coffee-Mode startet lediglich `systemd-inhibit --what=idle` (logind) und
# schreibt `<pid> <starttime>` atomar nach idle_inhibit.pid. Wir prüfen PID,
# `/proc/<pid>/stat`-Startzeit (falls vorhanden) und `/proc/<pid>/cmdline`,
# damit PID-Reuse oder fremde Prozesse den Standby niemals blockieren (INV-I01).
proc_starttime() {
    local stat_line tail
    local -a fields
    [[ -r "/proc/$1/stat" ]] || return 1
    IFS= read -r stat_line < "/proc/$1/stat" || return 1
    tail="${stat_line##*) }"
    read -ra fields <<< "$tail"
    [[ "${fields[19]:-}" =~ ^[0-9]+$ ]] || return 1
    printf '%s\n' "${fields[19]}"
}

proc_is_systemd_inhibit() {
    local pid="$1" arg base
    [[ -r "/proc/$pid/cmdline" ]] || return 1
    local idx=0
    while IFS= read -r -d '' arg && (( idx < 4 )); do
        base="${arg##*/}"
        if [[ "$base" == "systemd-inhibit" || "$base" == ".systemd-inhibit-wrapped" ]]; then
            return 0
        fi
        idx=$((idx + 1))
    done < "/proc/$pid/cmdline"
    return 1
}

caffeine_running() {
    local line pid expected_start="" actual_start=""
    [[ -r "$CAFFEINE_PID_FILE" ]] || return 1
    IFS= read -r line < "$CAFFEINE_PID_FILE" || return 1
    read -r pid expected_start _ <<< "$line"
    [[ "$pid" =~ ^[0-9]+$ ]] || return 1
    if [[ -n "$expected_start" ]]; then
        [[ "$expected_start" =~ ^[0-9]+$ ]] || return 1
        actual_start="$(proc_starttime "$pid")" || return 1
        [[ "$actual_start" == "$expected_start" ]] || return 1
    fi
    proc_is_systemd_inhibit "$pid" || return 1
    kill -0 "$pid" 2>/dev/null
}

# Interner Modus für swayidle: Aktion nur ausführen, wenn Caffeine aus ist.
if [[ "${1:-}" == "--run-if-awake" ]]; then
    shift
    caffeine_running && exit 0
    exec "$@"
fi

# Eigener Pfad, sicher gequotet für swayidles `sh -c`-Kommando-Strings (INV-C05).
SELF_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)" || exit 1
readonly SELF_QUOTED="$(printf %q "${SELF_DIR}/$(basename "${BASH_SOURCE[0]}")")"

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
