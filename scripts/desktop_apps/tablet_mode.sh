#!/usr/bin/env bash
# ── BalonixOS · Grafiktablett: Modus wechseln ───────────────────────────
#
# Schaltet zwischen zwei Betriebsarten um:
#
#   Tablet-Modus  → Niri/libinput erhält den Stift direkt. Druckstufen,
#                   Neigung und Stift-Tasten funktionieren in Krita, GIMP,
#                   Inkscape usw.
#   Maus-Modus    → Der Stift verhält sich wie eine absolute Maus und
#                   funktioniert dadurch auch in Programmen ohne
#                   Tablet-Unterstützung (z. B. Zed).
#
# Aufruf:
#   tablet_mode.sh            # umschalten
#   tablet_mode.sh on         # Maus-Modus starten
#   tablet_mode.sh off        # Tablet-Modus (Druckstufen) aktivieren
#   tablet_mode.sh status     # aktuellen Modus ausgeben
#
# Benötigt keine Root-Rechte (input-Gruppe + /dev/uinput).

set -euo pipefail

readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly REPO_DIR="$(cd "${SCRIPT_DIR}/../.." && pwd)"
readonly BRIDGE="${SCRIPT_DIR}/tablet_mouse_bridge.py"
if [[ -d "/etc/balonix-personal/settings" ]]; then
    readonly PERSONAL_DIR="/etc/balonix-personal"
elif [[ -d "$HOME/balonix-personal/settings" ]]; then
    readonly PERSONAL_DIR="$HOME/balonix-personal"
else
    readonly PERSONAL_DIR="$REPO_DIR"
fi
readonly MOUSE_SETTINGS="${PERSONAL_DIR}/settings/tablet_mouse.json"

readonly RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp}"
readonly PID_FILE="${RUNTIME_DIR}/balonix-tablet-mouse.pid"
readonly LOG_FILE="${RUNTIME_DIR}/balonix-tablet-mouse.log"

notify() {
    local title="$1"
    local body="$2"
    if command -v notify-send >/dev/null 2>&1; then
        notify-send --app-name="Tablet" --icon=input-tablet "$title" "$body" || true
    fi
}

bridge_pid() {
    local pid
    pid="$(cat "$PID_FILE" 2>/dev/null || true)"
    if [[ -n "${pid}" ]] && kill -0 "${pid}" 2>/dev/null; then
        printf '%s' "${pid}"
    fi
}

start_bridge() {
    if [[ -n "$(bridge_pid)" ]]; then
        return 0
    fi

    if [[ ! -f "${BRIDGE}" ]]; then
        printf 'Fehler: %s fehlt.\n' "${BRIDGE}" >&2
        return 1
    fi

    rm -f "${PID_FILE}"
    nohup python3 "${BRIDGE}" --settings "${MOUSE_SETTINGS}" >"${LOG_FILE}" 2>&1 &
    printf '%s' "$!" >"${PID_FILE}"

    # Kurz warten, bis Gerät und Grab stehen.
    local attempt
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        sleep 0.1
        if ! kill -0 "$(cat "${PID_FILE}")" 2>/dev/null; then
            break
        fi
    done

    if [[ -z "$(bridge_pid)" ]]; then
        rm -f "$PID_FILE"
        printf 'Fehler: Maus-Modus konnte nicht gestartet werden.\n' >&2
        [[ -f "${LOG_FILE}" ]] && tail -n 5 "${LOG_FILE}" >&2
        return 1
    fi
}

stop_bridge() {
    local pid
    pid="$(bridge_pid)"
    if [[ -z "${pid}" ]]; then
        rm -f "${PID_FILE}"
        return 0
    fi

    kill "${pid}" 2>/dev/null || true
    local attempt
    for attempt in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
        if ! kill -0 "${pid}" 2>/dev/null; then
            break
        fi
        sleep 0.05
    done

    if kill -0 "${pid}" 2>/dev/null; then
        kill -9 "${pid}" 2>/dev/null || true
    fi

    rm -f "${PID_FILE}"
}

case "${1:-toggle}" in
    on)
        if start_bridge; then
            notify "Maus-Modus" "Stift wirkt wie eine Maus – auch in Zed."
        else
            notify "Maus-Modus fehlgeschlagen" "Details: ${LOG_FILE}"
            exit 1
        fi
        ;;
    off)
        stop_bridge
        notify "Tablet-Modus" "Druckstufen aktiv – für Krita, GIMP und Inkscape."
        ;;
    status)
        if [[ -n "$(bridge_pid)" ]]; then
            printf 'maus\n'
        else
            printf 'tablet\n'
        fi
        ;;
    restart)
        if [[ -n "$(bridge_pid)" ]]; then
            stop_bridge
            if start_bridge; then
                notify "Maus-Modus" "Einstellungen übernommen."
            else
                notify "Maus-Modus fehlgeschlagen" "Details: ${LOG_FILE}"
                exit 1
            fi
        fi
        ;;
    toggle)
        if [[ -n "$(bridge_pid)" ]]; then
            stop_bridge
            notify "Tablet-Modus" "Druckstufen aktiv – für Krita, GIMP und Inkscape."
        else
            if start_bridge; then
                notify "Maus-Modus" "Stift wirkt wie eine Maus – auch in Zed."
            else
                notify "Maus-Modus fehlgeschlagen" "Details: ${LOG_FILE}"
                exit 1
            fi
        fi
        ;;
    *)
        printf 'Aufruf: %s [toggle|on|off|restart|status]\n' "$(basename "$0")" >&2
        exit 2
        ;;
esac
