#!/run/current-system/sw/bin/bash
# ==============================================================================
# 🤖 L2A Orchestrator
# ==============================================================================
# Main entry point for LLM tool calls. Takes JSON via stdin or --call,
# dispatches to the right script, returns JSON result.
#
# Usage:
#   echo '{"tool": "write_file", "args": {"path": "...", "content": "..."}}' \
#       | orchestrator.sh
#
#   orchestrator.sh --call '{"tool": "run_script", "args": {"script": "theme_ctl", "extra_args": ["toggle"]}}'
#
# Output: JSON {"success": true/false, "stdout": "...", "stderr": "..."}
#
# This is what Balo/llama-server or Hermes calls when invoking a tool.
# ==============================================================================
set -u  # NOTE: deliberately NOT using -e (we want to emit error JSON before exit)
           # NOTE: deliberately NOT using pipefail (jq errors should not abort mid-flow)

readonly RED='\033[0;31m'; readonly GREEN='\033[0;32m'; readonly NC='\033[0m'

die() { echo -e "${RED}❌ orchestrator: $*${NC}" >&2; exit 1; }

readonly BALONIX_ROOT="${BALONIX_ROOT:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)}"
readonly SCRIPT_DIR="$BALONIX_ROOT/scripts/agent"
command -v jq &>/dev/null || die "jq required"

# ─── Emit helpers (must be defined BEFORE parse section uses them) ──────────
emit_ok() {
    local stdout="$1" stderr="$2"
    jq -n --arg s "$stdout" --arg e "$stderr" \
        '{success: true, stdout: $s, stderr: $e}'
}

emit_error() {
    local msg="$1"
    jq -n --arg m "$msg" \
        '{success: false, error: $m}'
}

# ─── Parse args / stdin ───────────────────────────────────────────────────
CALL=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --call) CALL="$2"; shift 2 ;;
        --help|-h)
            sed -n '2,15p' "$0" | sed 's/^# \?//'
            exit 0
            ;;
        *) die "unknown arg: $1" ;;
    esac
done

if [ -z "$CALL" ]; then
    CALL="$(cat)"
fi

[ -n "$CALL" ] || die "no call provided (stdin or --call)"

# ─── Parse JSON ────────────────────────────────────────────────────────────
TOOL=$(echo "$CALL" | jq -r '.tool // empty' 2>/dev/null) || TOOL=""
if [ -z "$TOOL" ]; then
    emit_error "missing 'tool' field in call"
    exit 1
fi

ARGS_JSON=$(echo "$CALL" | jq -c '.args // {}' 2>/dev/null) || ARGS_JSON="{}"

# ─── Dispatch ──────────────────────────────────────────────────────────────
case "$TOOL" in
    write_file)
        # Extract path + content from args
        PATH_ARG=$(echo "$ARGS_JSON" | jq -r '.path // empty')
        CONTENT=$(echo "$ARGS_JSON" | jq -r '.content // empty')
        if [ -z "$PATH_ARG" ]; then
            emit_error "write_file: missing 'path' in args"; exit 1
        fi
        if [ -z "$CONTENT" ]; then
            emit_error "write_file: missing 'content' in args"; exit 1
        fi

        STDOUT=$(bash "$SCRIPT_DIR/write_file.sh" "$PATH_ARG" --content "$CONTENT" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    run_script)
        SCRIPT_NAME=$(echo "$ARGS_JSON" | jq -r '.script // empty')
        if [ -z "$SCRIPT_NAME" ]; then
            emit_error "run_script: missing 'script' in args"; exit 1
        fi
        # extra_args is a JSON array — pass each as separate arg
        EXTRA_ARGS=()
        while IFS= read -r arg; do
            [ -n "$arg" ] && EXTRA_ARGS+=("$arg")
        done < <(echo "$ARGS_JSON" | jq -r '.extra_args[]? // empty')

        STDOUT=$(bash "$SCRIPT_DIR/run_script.sh" "$SCRIPT_NAME" "${EXTRA_ARGS[@]}" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    rebuild)
        FLAKE_TARGET=$(echo "$ARGS_JSON" | jq -r '.target // "desktop"')
        STDOUT=$(bash "$SCRIPT_DIR/rebuild.sh" ".#$FLAKE_TARGET" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    graphify.query)
        QUERY=$(echo "$ARGS_JSON" | jq -r '.query // empty')
        [ -n "$QUERY" ] || { emit_error "graphify.query: missing 'query'"; exit 1; }
        STDOUT=$(cd "$BALONIX_ROOT" && graphify query "$QUERY" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    graphify.explain)
        CONCEPT=$(echo "$ARGS_JSON" | jq -r '.concept // empty')
        [ -n "$CONCEPT" ] || { emit_error "graphify.explain: missing 'concept'"; exit 1; }
        STDOUT=$(cd "$BALONIX_ROOT" && graphify explain "$CONCEPT" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    manifest.read)
        STDOUT=$(cat "$BALONIX_ROOT/settings/agent-manifest.md" 2>&1) \
            && emit_ok "$STDOUT" "" \
            || emit_error "$STDOUT"
        ;;

    list_tools)
        # Returns the tool catalog as JSON for LLM context
        jq '.tools | with_entries(.value |= map({name: .name, description: .description}))' \
            "$BALONIX_ROOT/settings/agent-tools/registry.json" \
            || emit_error "list_tools: registry parse failed"
        ;;

    *)
        emit_error "unknown tool: $TOOL. Use 'list_tools' to see available."
        exit 1
        ;;
esac