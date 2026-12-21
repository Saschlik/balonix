#!/usr/bin/env bash
# ==============================================================================
#  BALONIX AUTOMATIC DRIVE MONITOR & NOTIFIER
# ==============================================================================
#  Monitors udisks2 DBus events in real-time. When a new USB drive,
#  external storage, or encrypted LUKS volume is connected, it displays a
#  desktop notification with interactive actions (Unlock/Mount, Open, Eject).
# ==============================================================================

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DRIVE_MANAGER="${SCRIPT_DIR}/drive_manager.sh"

log_info() {
    echo "[DRIVE-MONITOR] $1"
}

handle_device_added() {
    local object_path="$1"
    
    # Allow udev/kernel time to settle
    sleep 0.5

    # Extract block device name (e.g. /org/freedesktop/UDisks2/block_devices/sdb1 -> sdb1)
    local dev_name="${object_path##*/}"
    local dev_path="/dev/${dev_name}"

    if [ ! -b "$dev_path" ]; then
        return
    fi

    # Query device info via udisksctl / lsblk
    local fstype label size
    fstype=$(lsblk -no FSTYPE "$dev_path" 2>/dev/null || true)
    label=$(lsblk -no LABEL "$dev_path" 2>/dev/null || true)
    size=$(lsblk -no SIZE "$dev_path" 2>/dev/null || true)
    
    [ -z "$label" ] && label="$dev_name"

    log_info "Detected new block device: $dev_path ($label, $fstype, $size)"

    # Filter out system root/boot drives
    if [[ "$dev_name" =~ ^(nvme0n1p|sda1|sda2)$ ]]; then
        return
    fi

    # Check if configured in drive_manager.sh
    local target_name=""
    if [ -x "$DRIVE_MANAGER" ]; then
        target_name=$(grep -E "^DRIVES\[\"[a-zA-Z0-9_]+\"\]=" "$DRIVE_MANAGER" | grep "$dev_name" | cut -d'"' -f2 || true)
    fi

    local title="💾 Neues Laufwerk angeschlossen"
    local body="Gerät: ${label} (${size:-unbekannt})\nTyp: ${fstype:-Partition}"

    # Generate interactive notification via notify-send
    if command -v notify-send &>/dev/null; then
        local action
        action=$(notify-send \
            --app-name="Balonix Drive Monitor" \
            --icon="drive-removable-media" \
            --urgency=normal \
            --action="mount=Einhängen / Entsperren" \
            --action="open=Öffnen" \
            --action="eject=Sicher Auswerfen" \
            "$title" "$body" 2>/dev/null || true)

        case "$action" in
            mount)
                if [ -n "$target_name" ] && [ -x "$DRIVE_MANAGER" ]; then
                    bash "$DRIVE_MANAGER" unlock "$target_name"
                else
                    udisksctl mount -b "$dev_path" 2>/dev/null || true
                fi
                ;;
            open)
                local mountpoint
                mountpoint=$(lsblk -no MOUNTPOINT "$dev_path" 2>/dev/null || true)
                if [ -n "$mountpoint" ]; then
                    xdg-open "$mountpoint" 2>/dev/null &
                else
                    if [ -n "$target_name" ] && [ -x "$DRIVE_MANAGER" ]; then
                        bash "$DRIVE_MANAGER" unlock "$target_name"
                        local mnt
                        mnt=$(lsblk -no MOUNTPOINT "$dev_path" 2>/dev/null || true)
                        [ -n "$mnt" ] && xdg-open "$mnt" 2>/dev/null &
                    fi
                fi
                ;;
            eject)
                if [ -n "$target_name" ] && [ -x "$DRIVE_MANAGER" ]; then
                    bash "$DRIVE_MANAGER" lock "$target_name"
                else
                    udisksctl unmount -b "$dev_path" 2>/dev/null || true
                    udisksctl power-off -b "$dev_path" 2>/dev/null || true
                fi
                ;;
        esac
    fi
}

main() {
    log_info "Starting udisks2 event monitor..."

    if ! command -v udisksctl &>/dev/null; then
        echo "[ERROR] udisksctl is not installed!" >&2
        exit 1
    fi

    # Monitor udisksctl events line by line
    udisksctl monitor | while IFS= read -r line; do
        if [[ "$line" =~ Added[[:space:]]+(/org/freedesktop/UDisks2/block_devices/[a-zA-Z0-9_]+) ]]; then
            local obj_path="${BASH_REMATCH[1]}"
            handle_device_added "$obj_path" &
        fi
    done
}

main "$@"
