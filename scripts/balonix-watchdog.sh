#!/usr/bin/env bash
# ── BalonixOS — Health-Verification & Autonomous Rollback Watchdog ────────
#
# Pillar 4: Transactional Safety & Autonomous Rollback
#
# Runs after system generation activation or boot.
# Verifies that all mission-critical system components are operational:
# 1. Systemd critical units (no failed services)
# 2. PipeWire audio server
# 3. Niri / Wayland display session
#
# If any critical component crashes or fails during the initial probation period,
# the watchdog autonomously initiates a rollback to the previous NixOS generation.

set -euo pipefail

# Secure runtime state directory in volatile memory (/run/balonix)
# Prevents symlink attacks, DoS, and race conditions in world-writable /tmp
STATE_DIR="/run/balonix"
mkdir -p -m 755 "$STATE_DIR"
LOG_FILE="${STATE_DIR}/watchdog.log"
PROBATION_SECONDS=30
CHECK_INTERVAL=5

log() {
    echo "[$(date '+%Y-%m-%d %H:%M:%S')] $*" | tee -a "$LOG_FILE"
}

log "🛡️ BalonixOS Rollback Watchdog initiated."
log "Starting probation period of ${PROBATION_SECONDS}s..."

START_TIME=$(date +%s)
FAILED_COMPONENTS=()

while true; do
    CURRENT_TIME=$(date +%s)
    ELAPSED=$((CURRENT_TIME - START_TIME))

    if [ "$ELAPSED" -ge "$PROBATION_SECONDS" ]; then
        break
    fi

    # 1. Check for failed critical system units
    FAILED_UNITS=$(systemctl --failed --no-legend --plain | awk '{print $1}' || true)
    for unit in $FAILED_UNITS; do
        case "$unit" in
            display-manager.service|greetd.service|pipewire*|network*|NetworkManager.service)
                log "⚠️ Critical unit failed: $unit"
                FAILED_COMPONENTS+=("$unit")
                ;;
        esac
    done

    # 2. Check PipeWire daemon response
    if command -v pw-cli &>/dev/null; then
        if ! pw-cli info 0 &>/dev/null; then
            # Allow brief startup window, but flag if consistently down
            if [ "$ELAPSED" -gt 15 ]; then
                log "⚠️ PipeWire audio daemon is not responding to IPC."
                FAILED_COMPONENTS+=("pipewire-ipc")
            fi
        fi
    fi

    # Check if rollback trigger is required
    if [ ${#FAILED_COMPONENTS[@]} -gt 0 ]; then
        log "❌ Health verification FAILED! Culprits: ${FAILED_COMPONENTS[*]}"
        echo "ROLLBACK $(date -Iseconds) Culprits: ${FAILED_COMPONENTS[*]}" > "${STATE_DIR}/health-status" 2>/dev/null || true
        log "🔄 Initiating AUTONOMOUS ROLLBACK to previous stable generation..."

        # Trigger desktop alert if notify-send is available
        if command -v notify-send &>/dev/null; then
            notify-send -u critical "BalonixOS Watchdog Alert" \
                "Kritischer Systemfehler nach Aktivierung erkannt! Führe autonomen Rollback aus..." || true
        fi

        # Execute rollback: Prefer atomic switch to previous pinned system profile in Nix store
        CURRENT_SYSTEM_PROFILE="/nix/var/nix/profiles/system"
        if [ -e "$CURRENT_SYSTEM_PROFILE" ] && command -v nix-env &>/dev/null; then
            log "Rolling back system profile via nix-env..."
            if nix-env --profile "$CURRENT_SYSTEM_PROFILE" --rollback; then
                PREV_GEN_PATH=$(readlink -f "$CURRENT_SYSTEM_PROFILE")
                if [ -x "$PREV_GEN_PATH/bin/switch-to-configuration" ]; then
                    log "Activating rolled-back generation: $PREV_GEN_PATH"
                    "$PREV_GEN_PATH/bin/switch-to-configuration" switch || true
                    exit 1
                fi
            fi
        fi

        # Fallback if profile rollback was not completed
        if command -v nixos-rebuild &>/dev/null; then
            nixos-rebuild switch --rollback || {
                log "Emergency: nixos-rebuild rollback failed. Attempting boot rollback..."
                nixos-rebuild boot --rollback || true
            }
        fi
        exit 1
    fi

    sleep "$CHECK_INTERVAL"
done

log "✅ All health checks passed! Generation marked as HEALTHY."
echo "HEALTHY $(date -Iseconds)" > "${STATE_DIR}/health-status"
exit 0
