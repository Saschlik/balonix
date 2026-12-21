#!/run/current-system/sw/bin/bash
# ==============================================================================
# 🔧 L2A Tool: run_script
# ==============================================================================
# Executes a pre-approved script from the agent-tools/registry.json allow-list.
# Refuses anything not explicitly allowed. Logs to agent-logs.md.
#
# Usage:
#   run_script.sh <script_name> [args...]
#
# Example:
#   run_script.sh theme_ctl toggle
#   run_script.sh random_theme
#   run_script.sh audio_switch
# ==============================================================================
set -euo pipefail

readonly RED='\033[0;31m'; readonly GREEN='\033[0;32m'; readonly YELLOW='\033[1;33m'; readonly CYAN='\033[0\036m'; readonly NC='\033[0m'

die() { echo -e "${RED}❌ run_script: $*${NC}" >&2; exit 1; }
ok()  { echo -e "${GREEN}✓${NC} $*"; }
warn(){ echo -e "${YELLOW}⚠${NC} $*"; }

# ─── Args ───────────────────────────────────────────────────────────────────
SCRIPT_NAME="${1:-}"
shift 2>/dev/null || true

[ -n "$SCRIPT_NAME" ] || die "usage: $0 <script_name> [args...]"

# ─── Resolve registry ───────────────────────────────────────────────────────
readonly BALONIX_ROOT="${BALONIX_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
readonly PERSONAL_ROOT="${BALONIX_PERSONAL_REPO:-$([ -d /etc/balonix-personal/settings ] && echo /etc/balonix-personal || ([ -d "$HOME/balonix-personal/settings" ] && echo "$HOME/balonix-personal" || echo "$BALONIX_ROOT"))}"
readonly REGISTRY="$PERSONAL_ROOT/settings/agent-tools/registry.json"

[ -f "$REGISTRY" ] || die "registry not found: $REGISTRY"
command -v jq &>/dev/null || die "jq required for registry lookup (install: nix-env -iA nixpkgs.jq)"

# ─── Look up script in allow-list ──────────────────────────────────────────
ALLOW_ENTRY=$(jq -r --arg name "$SCRIPT_NAME" \
    '.tools.side_effects[] | select(.name == "run_script") | .allow_list[] | select(.name == $name)' \
    "$REGISTRY")

if [ -z "$ALLOW_ENTRY" ]; then
    die "REFUSED: '$SCRIPT_NAME' is not in registry allow-list. Add it to settings/agent-tools/registry.json first."
fi

# Extract script path and arg whitelist
SCRIPT_PATH=$(echo "$ALLOW_ENTRY" | jq -r '.script')
ALLOWED_ARGS=$(echo "$ALLOW_ENTRY" | jq -r '.args | join(" ")')

# Resolve to absolute path
ABS_SCRIPT="$BALONIX_ROOT/$SCRIPT_PATH"
[ -f "$ABS_SCRIPT" ] || die "script not found at $ABS_SCRIPT"
[ -x "$ABS_SCRIPT" ] || chmod +x "$ABS_SCRIPT"

# ─── Validate args ─────────────────────────────────────────────────────────
ALLOWED_COUNT=$(echo "$ALLOW_ENTRY" | jq -r '.args | length')
if [ "$ALLOWED_COUNT" -eq 0 ] && [ "$#" -gt 0 ]; then
    die "REFUSED: $SCRIPT_NAME takes 0 arguments, but $# arguments were provided: $*"
fi

if [ "$ALLOWED_COUNT" -gt 0 ]; then
    for arg in "$@"; do
        IS_PERMITTED=$(echo "$ALLOW_ENTRY" | jq -r --arg a "$arg" '.args | index($a) != null')
        if [ "$IS_PERMITTED" != "true" ]; then
            die "REFUSED: arg '$arg' not in allow-list for $SCRIPT_NAME. Allowed: $(echo "$ALLOW_ENTRY" | jq -r '.args | join(", ")')"
        fi
    done
fi

# ─── Rate limit (simple) ──────────────────────────────────────────────────
# 5/min — uses settings/agent-tools/.rate-limit file
readonly RL_FILE="$BALONIX_ROOT/settings/agent-tools/.rate-limit"
readonly NOW="$(date +%s)"
readonly WINDOW=60
readonly MAX_PER_WINDOW=5

if [ -f "$RL_FILE" ]; then
    # Remove entries older than WINDOW
    awk -v now="$NOW" -v win="$WINDOW" '$1 > now - win' "$RL_FILE" > "$RL_FILE.tmp" \
        && mv "$RL_FILE.tmp" "$RL_FILE"
fi
RECENT_COUNT=$(wc -l < "$RL_FILE" 2>/dev/null || echo 0)
if [ "$RECENT_COUNT" -ge "$MAX_PER_WINDOW" ]; then
    die "rate-limit: $MAX_PER_WINDOW invocations per ${WINDOW}s exceeded"
fi
echo "$NOW $SCRIPT_NAME" >> "$RL_FILE"

# ─── Log start ─────────────────────────────────────────────────────────────
readonly LOGS="$BALONIX_ROOT/settings/agent-logs.md"
readonly START_TIME="$(date '+%Y-%m-%d %H:%M:%S')"
readonly TIMER_START="$NOW"

{
    echo ""
    echo "## $START_TIME — run_script: $SCRIPT_NAME $@"
    echo "**Script**: \`$SCRIPT_PATH\`"
    echo "**Args**: \`$*\`"
    echo "**Status**: running..."
} >> "$LOGS"

# ─── Execute ───────────────────────────────────────────────────────────────
echo -e "${CYAN}▶ running: $SCRIPT_PATH $@${NC}"
EXIT_CODE=0
"$ABS_SCRIPT" "$@" || EXIT_CODE=$?

# ─── Log end ───────────────────────────────────────────────────────────────
readonly END_TIME="$(date '+%Y-%m-%d %H:%M:%S')"
readonly DURATION=$(( $(date +%s) - TIMER_START ))

# Replace the "running..." line with the final status
if [ -f "$LOGS" ]; then
    # Find and replace the last "Status: running..." line
    sed -i "s|^\\*\\*Status\\*\\*: running\\.\\.\\.|**Status**: $([ $EXIT_CODE -eq 0 ] && echo '✓ success' || echo '✗ failed (exit '$EXIT_CODE')') (took ${DURATION}s)|" "$LOGS"
fi

if [ "$EXIT_CODE" -eq 0 ]; then
    ok "script completed in ${DURATION}s"
else
    die "script exited with code $EXIT_CODE after ${DURATION}s"
fi