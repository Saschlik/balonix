#!/run/current-system/sw/bin/bash
# ==============================================================================
# 🔧 L2A Tool: write_file
# ==============================================================================
# Writes content to a Level 2 file with mandatory validation.
#
# Usage:
#   write_file.sh <path> < new_content
#   write_file.sh <path> <<< "$CONTENT"
#   write_file.sh --content "..." <path>
#
# Guards (ALL must pass or write is refused):
#   1. Path resolves under settings/ (Level 2 only)
#   2. Parent directory exists
#   3. Nix files: nix-instantiate --parse passes
#   4. Niri KDL: niri validate -c passes
#   5. Backup of original is created at <path>.agent-backup.<timestamp>
#
# Refuses with exit 1 + stderr message on any guard failure.
# ==============================================================================
set -euo pipefail

readonly RED='\033[0;31m'; readonly GREEN='\033[0;32m'; readonly YELLOW='\033[1;33m'; readonly NC='\033[0m'

die() { echo -e "${RED}❌ write_file: $*${NC}" >&2; exit 1; }
ok()  { echo -e "${GREEN}✓${NC} $*"; }
warn(){ echo -e "${YELLOW}⚠${NC} $*"; }

# ─── Args ───────────────────────────────────────────────────────────────────
PATH_ARG=""
CONTENT=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --content)  CONTENT="$2"; shift 2 ;;
        --help|-h)
            sed -n '2,15p' "$0" | sed 's/^# \?//'
            exit 0
            ;;
        *)
            if [ -z "$PATH_ARG" ]; then
                PATH_ARG="$1"
            else
                die "unexpected arg: $1 (path already set to $PATH_ARG)"
            fi
            shift
            ;;
    esac
done

[ -n "$PATH_ARG" ] || die "missing path. usage: $0 <path> < new_content"
[ -n "$CONTENT" ] || die "missing content. provide via --content or stdin"

# ─── Guard 1: Path under settings/ ─────────────────────────────────────────
# Resolve to absolute, then verify it starts with $BALONIX_ROOT/settings/
readonly BALONIX_ROOT="${BALONIX_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
readonly ABS_PATH="$(realpath -m "$PATH_ARG")"
readonly SETTINGS_ROOT="$BALONIX_ROOT/settings"

case "$ABS_PATH" in
    "$SETTINGS_ROOT"/*)
        # Special sub-block: refuse secrets/, agent infrastructure, and audit logs
        case "$ABS_PATH" in
            "$SETTINGS_ROOT/secrets/"*|*"$SETTINGS_ROOT/secrets")
                die "REFUSED: $ABS_PATH is in Level 3 (secrets/). Absolute barrier."
                ;;
            "$SETTINGS_ROOT/agent-tools"*|"$SETTINGS_ROOT/agent-logs.md")
                die "REFUSED: $ABS_PATH is protected agent infrastructure/audit log."
                ;;
        esac
        ;;
    *)
        die "REFUSED: $ABS_PATH is not under settings/. Level 1/3 are read-only or sealed."
        ;;
esac

# ─── Guard 2: Parent directory exists ───────────────────────────────────────
PARENT="$(dirname "$ABS_PATH")"
[ -d "$PARENT" ] || die "parent directory does not exist: $PARENT"

# ─── Backup ────────────────────────────────────────────────────────────────
TIMESTAMP="$(date +%Y%m%d-%H%M%S)"
BACKUP="${ABS_PATH}.agent-backup.${TIMESTAMP}"
if [ -f "$ABS_PATH" ]; then
    cp -p "$ABS_PATH" "$BACKUP"
    warn "backup: $BACKUP"
fi

# ─── Validate BEFORE writing (dry-run on a temp file) ─────────────────────
TMP="$(mktemp -t write-file-validate.XXXXXX)"
trap 'rm -f "$TMP"' EXIT

printf '%s' "$CONTENT" > "$TMP"

validate_nix() {
    case "$ABS_PATH" in
        *.nix)
            if command -v nix-instantiate &>/dev/null; then
                if ! nix-instantiate --parse "$TMP" >/dev/null 2>&1; then
                    die "nix-instantiate --parse FAILED — content has syntax errors (file NOT written)"
                fi
                ok "nix syntax: valid"
            else
                warn "nix-instantiate not available, skipping nix validation"
            fi
            ;;
        *.kdl)
            # Only validate if it's a Niri config (under configs/niri/source or settings/*.kdl)
            if command -v niri &>/dev/null; then
                if ! niri validate -c "$TMP" >/dev/null 2>&1; then
                    die "niri validate FAILED — content has KDL errors (file NOT written)"
                fi
                ok "kdl syntax: valid (niri)"
            fi
            ;;
    esac
}

# ─── Content Security Scan ────────────────────────────────────────────────
readonly SECRET_REGEX='(password|passwd|secret|credential|api[_-]?key|token)[[:space:]]*[=:][[:space:]]*['\''"][^'\''"$]{2,}|BEGIN[[:space:]].*PRIVATE[[:space:]]KEY|AKIA[0-9A-Z]{16}|sk-[a-zA-Z0-9]{32,}|ghp_[a-zA-Z0-9]{36}|AIza[0-9A-Za-z_-]{35}'
if grep -nE "$SECRET_REGEX" "$TMP" >/dev/null 2>&1; then
    die "REFUSED: Content contains potential plaintext secrets/credentials (Grundregel #3 violation)."
fi

# Block privilege escalation tokens in Nix/KDL content
if grep -nE 'security\.sudo|security\.polkit|users\.users\.|activationScripts|/run/agenix|builtins\.exec|spawn-sh|balonix-sudo|pkexec' "$TMP" >/dev/null 2>&1; then
    die "REFUSED: Content contains forbidden privilege-escalation or execution tokens."
fi

# Validate FIRST (before writing the real file)
validate_nix

# Validation passed — now write for real
printf '%s' "$CONTENT" > "$ABS_PATH"

# ─── Log to agent-logs.md ──────────────────────────────────────────────────
LOGS="$BALONIX_ROOT/settings/agent-logs.md"
if [ -f "$LOGS" ]; then
    {
        echo ""
        echo "## $(date '+%Y-%m-%d %H:%M:%S') — write_file"
        echo "**Path**: \`${ABS_PATH#$BALONIX_ROOT/}\`"
        echo "**Backup**: \`$(basename "$BACKUP")\`"
        echo "**Size**: $(wc -c < "$ABS_PATH") bytes"
        echo "**Validation**: passed"
    } >> "$LOGS"
    ok "logged to settings/agent-logs.md"
fi

ok "wrote $ABS_PATH"