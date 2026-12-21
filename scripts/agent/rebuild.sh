#!/run/current-system/sw/bin/bash
# ==============================================================================
# 🔧 L2A Tool: rebuild
# ==============================================================================
# Wraps nixos-rebuild switch with mandatory dry-run, user confirmation, and
# post-rebuild verification. Refuses if any guard fails.
#
# Usage:
#   rebuild.sh [flake_target]
#   rebuild.sh                              # defaults to .#desktop
#   rebuild.sh .#laptop
#
# Guards:
#   1. Nix dry-run must succeed
#   2. User must explicitly confirm ("yes" to prompt)
#   3. Build must succeed
#   4. Switch must succeed
#   5. Post-switch status check
#
# This script is in the registry's side_effects but with rate-limit 1/15min.
# ==============================================================================
set -euo pipefail

readonly RED='\033[0;31m'; readonly GREEN='\033[0;32m'; readonly YELLOW='\033[1;33m'; readonly CYAN='\033[0;36m'; NC='\033[0m'

die() { echo -e "${RED}❌ rebuild: $*${NC}" >&2; exit 1; }
ok()  { echo -e "${GREEN}✓${NC} $*"; }
warn(){ echo -e "${YELLOW}⚠${NC} $*"; }

FLAKE_TARGET="${1:-.#desktop}"
if [[ "$FLAKE_TARGET" =~ ^- ]] || [[ ! "$FLAKE_TARGET" =~ ^(\.#[a-zA-Z0-9_\-]+|[a-zA-Z0-9_\-\.\/#]+)$ ]]; then
    die "Invalid flake target: '$FLAKE_TARGET'"
fi

readonly BALONIX_ROOT="${BALONIX_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"

# Secure runtime log directory setup
readonly RUNTIME_LOG_DIR="${XDG_RUNTIME_DIR:-/tmp/balonix-runtime-$(id -u)}"
mkdir -p -m 700 "$RUNTIME_LOG_DIR"
readonly DRY_RUN_LOG=$(mktemp "${RUNTIME_LOG_DIR}/rebuild-dry-run.XXXXXX.log")
readonly APPLY_LOG=$(mktemp "${RUNTIME_LOG_DIR}/rebuild-apply.XXXXXX.log")
cleanup_logs() {
    rm -f "$DRY_RUN_LOG" "$APPLY_LOG" 2>/dev/null || true
}
trap cleanup_logs EXIT

cd "$BALONIX_ROOT"

# ─── Rate limit: 1 per 15 min ─────────────────────────────────────────────
readonly RL_FILE="$BALONIX_ROOT/settings/agent-tools/.rebuild-rate-limit"
readonly NOW="$(date +%s)"
readonly WINDOW=900
if [ -f "$RL_FILE" ]; then
    LAST_REBUILD=$(cat "$RL_FILE")
    ELAPSED=$((NOW - LAST_REBUILD))
    if [ "$ELAPSED" -lt "$WINDOW" ]; then
        REMAINING=$(( (WINDOW - ELAPSED) / 60 ))
        die "rate-limit: last rebuild was ${ELAPSED}s ago, must wait ${REMAINING} more minutes"
    fi
fi

# ─── Log start ─────────────────────────────────────────────────────────────
readonly LOGS="$BALONIX_ROOT/settings/agent-logs.md"
readonly START_TIME="$(date '+%Y-%m-%d %H:%M:%S')"
{
    echo ""
    echo "## $START_TIME — rebuild: $FLAKE_TARGET"
    echo "**Status**: starting..."
} >> "$LOGS"

# ─── 1. Dry-run ────────────────────────────────────────────────────────────
echo -e "${CYAN}▶ Step 1: Dry-run (no changes)...${NC}"
if ! nix build "$FLAKE_TARGET.config.system.build.toplevel" --dry-run 2>&1 | tee "$DRY_RUN_LOG"; then
    die "dry-run FAILED. See $DRY_RUN_LOG"
fi
ok "dry-run succeeded"

# ─── 2. Show diff summary ─────────────────────────────────────────────────
echo ""
echo -e "${CYAN}▶ Step 2: Diff summary${NC}"
LOCAL_GEN=$(readlink /nix/var/nix/profiles/system 2>/dev/null || echo "unknown")
echo "  Current generation: $LOCAL_GEN"
echo "  Target: $FLAKE_TARGET"
echo ""

# ─── 3. Confirm ───────────────────────────────────────────────────────────
echo -e "${YELLOW}⚠ This will switch the entire NixOS system.${NC}"
echo -e "${YELLOW}  All open programs continue running. Kernel/sd-image changes need a reboot.${NC}"
echo ""
read -r -p "Apply rebuild? [y/N] " response
case "$response" in
    [yY][eE][sS]|[yY]) ;;
    *)
        warn "aborted by user"
        exit 1
        ;;
esac

# ─── 4. Build + Switch ────────────────────────────────────────────────────
echo ""
echo -e "${CYAN}▶ Step 3: sudo nixos-rebuild switch...${NC}"
echo "$NOW" > "$RL_FILE"

# sudo is required for `switch`
if ! sudo nixos-rebuild switch --flake "$FLAKE_TARGET" 2>&1 | tee "$APPLY_LOG"; then
    die "rebuild FAILED. See $APPLY_LOG"
fi
ok "rebuild applied"

# ─── 5. Post-switch verify ────────────────────────────────────────────────
echo ""
echo -e "${CYAN}▶ Step 4: Post-switch verification${NC}"
NEW_GEN=$(readlink /nix/var/nix/profiles/system)
if [ "$NEW_GEN" != "$LOCAL_GEN" ]; then
    ok "generation changed: $LOCAL_GEN → $NEW_GEN"
else
    warn "generation did NOT change — rebuild had no effect?"
fi

# Log final
readonly END_TIME="$(date '+%Y-%m-%d %H:%M:%S')"
if [ -f "$LOGS" ]; then
    sed -i "s|^\\*\\*Status\\*\\*: starting\\.\\.\\.|**Status**: ✓ rebuilt successfully (new gen: $NEW_GEN)|" "$LOGS"
fi

ok "rebuild complete"