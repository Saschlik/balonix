#!/usr/bin/env bash
# ==============================================================================
#  BALONIX NIXOS SYSTEM UPDATER & REBUILDER
#  Description: Safe 2-layer BalonixOS updater. Delegates to packaged
#               `balonix-update` when available; otherwise performs an atomic
#               flake-input update (`balonix` or all inputs) with flake.lock
#               backup/rollback and verified nixos-rebuild build before switch.
# ==============================================================================

set -euo pipefail

if command -v balonix-update >/dev/null 2>&1; then
    exec balonix-update "$@"
fi

REPO_DIR="${BALONIX_REPO:-$([ -d /etc/balonix ] && echo /etc/balonix || echo "$HOME/balonixOS")}"
PERSONAL_DIR="${BALONIX_PERSONAL_REPO:-$([ -d /etc/balonix-personal ] && echo /etc/balonix-personal || ([ -d "$HOME/balonix-personal" ] && echo "$HOME/balonix-personal" || echo "$REPO_DIR"))}"
[ -d "$PERSONAL_DIR" ] || PERSONAL_DIR="$REPO_DIR"
REAL_REPO=$(readlink -f "$PERSONAL_DIR" 2>/dev/null || echo "$PERSONAL_DIR")
HOST="${BALONIX_HOST:-desktop}"

MODE="os"
ACTION="switch"
SUDO_CMD="sudo"

for arg in "$@"; do
    case "$arg" in
        --all|--packages|--update-flake) MODE="all" ;;
        --os) MODE="os" ;;
        --build|--check-only) ACTION="build" ;;
        --auto) ACTION="auto" ;;
        --boot) ACTION="boot" ;;
        --test) ACTION="test" ;;
        --switch|-y|--yes) ACTION="switch" ;;
        --check)
            echo "[INFO] Fuer --check bitte 'balonix-update --check' nach System-Rebuild verwenden."
            exit 0
            ;;
        --rollback)
            exec sudo nixos-rebuild switch --rollback
            ;;
        --generations)
            exec sudo nix-env --list-generations --profile /nix/var/nix/profiles/system
            ;;
        --gc)
            exec sudo nix-collect-garbage --delete-older-than 14d
            ;;
        --sudo-cmd=*)
            SUDO_CMD="${arg#--sudo-cmd=}"
            ;;
        --help|-h)
            cat <<'EOF'
Verwendung: update_balonix.sh [--os|--all] [--build|--test|--switch] [--rollback] [--gc]
Delegiert automatisch an 'balonix-update', sobald das Systempaket aktiv ist.
EOF
            exit 0
            ;;
    esac
done

# Zweiphasiges Parsen fuer `--sudo-cmd PFAD`
prev=""
for arg in "$@"; do
    if [ "$prev" = "--sudo-cmd" ]; then
        SUDO_CMD="$arg"
        break
    fi
    prev="$arg"
done

LOCK_FILE="$REAL_REPO/flake.lock"
LOCK_BACKUP=""
TMP_BUILD_DIR=""
COMMITTED=false

cleanup() {
    local rc=$?
    if [ "$rc" -ne 0 ] && [ -n "$LOCK_BACKUP" ] && [ -f "$LOCK_BACKUP" ] && [ "$COMMITTED" != true ]; then
        cp -f "$LOCK_BACKUP" "$LOCK_FILE" 2>/dev/null || true
        echo "[WARN] Update fehlgeschlagen — flake.lock wurde auf den vorherigen Stand zurückgesetzt." >&2
    fi
    [ -n "$LOCK_BACKUP" ] && rm -f "$LOCK_BACKUP" 2>/dev/null || true
    [ -n "$TMP_BUILD_DIR" ] && rm -rf "$TMP_BUILD_DIR" 2>/dev/null || true
    exit "$rc"
}
trap cleanup EXIT INT TERM

if [ -f "$LOCK_FILE" ]; then
    LOCK_BACKUP=$(mktemp /tmp/balonix-flake-lock-XXXXXX)
    cp -f "$LOCK_FILE" "$LOCK_BACKUP"
fi

if [ "$MODE" = "os" ] && grep -Eq '(^|[[:space:].])balonix[[:space:]]*=' "$REAL_REPO/flake.nix" 2>/dev/null; then
    nix --extra-experimental-features "nix-command flakes" flake update balonix --flake "$REAL_REPO"
else
    nix --extra-experimental-features "nix-command flakes" flake update --flake "$REAL_REPO"
fi

TMP_BUILD_DIR=$(mktemp -d /tmp/balonix-build-XXXXXX)
(
    cd "$TMP_BUILD_DIR"
    nixos-rebuild build --flake "$REAL_REPO#$HOST"
)
COMMITTED=true

elevate() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif [ "$(basename "$SUDO_CMD")" = "balonix-sudo" ]; then
        "$SUDO_CMD" --action "BalonixOS aktualisieren" --reason "Systemgeneration aktivieren" -- "$@"
    else
        "$SUDO_CMD" "$@"
    fi
}

needs_staged_boot() {
    local new_sys="$1"
    [ -d "$new_sys" ] && [ -d /run/current-system ] || return 1
    local sub cur new
    for sub in kernel initrd kernel-modules systemd sw/bin/niri; do
        cur=$(readlink -f "/run/current-system/$sub" 2>/dev/null || true)
        new=$(readlink -f "$new_sys/$sub" 2>/dev/null || true)
        if [ -n "$cur" ] && [ -n "$new" ] && [ "$cur" != "$new" ]; then
            return 0
        fi
    done
    return 1
}

case "$ACTION" in
    build) echo "[ OK ] Build geprueft ($REAL_REPO#$HOST)." ;;
    boot)  elevate nixos-rebuild boot --flake "$REAL_REPO#$HOST" ;;
    test)  elevate nixos-rebuild test --flake "$REAL_REPO#$HOST" ;;
    switch) elevate nixos-rebuild switch --flake "$REAL_REPO#$HOST" ;;
    auto)
        if needs_staged_boot "$TMP_BUILD_DIR/result"; then
            echo "[INFO] Kern-Änderung erkannt — merke Generation sicher für den nächsten Neustart vor (boot)."
            elevate nixos-rebuild boot --flake "$REAL_REPO#$HOST"
        else
            elevate nixos-rebuild switch --flake "$REAL_REPO#$HOST"
        fi
        ;;
esac
