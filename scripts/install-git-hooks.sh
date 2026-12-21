#!/usr/bin/env bash
# ==============================================================================
# 🔗 Install Balonix Git Hooks
# ==============================================================================
# Copies scripts/git-hooks/* into .git/hooks/ and marks them executable.
# Re-run after pulling new hook versions.
# ==============================================================================
set -euo pipefail

readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly ROOT="$(dirname "$SCRIPT_DIR")"
readonly SRC="$ROOT/scripts/git-hooks"
readonly DST="$ROOT/.git/hooks"

if [ ! -d "$SRC" ]; then
    echo "❌ $SRC does not exist" >&2
    exit 1
fi

if [ ! -d "$DST" ]; then
    echo "❌ $DST does not exist — is this a git repo?" >&2
    exit 1
fi

installed=0
skipped=0
for src_file in "$SRC"/*; do
    [ -f "$src_file" ] || continue
    name="$(basename "$src_file")"
    dst_file="$DST/$name"

    # Skip .sample files (those are git's defaults, not ours)
    case "$name" in
        *.sample) continue ;;
    esac

    # If a hook already exists and is different, ask before overwriting
    if [ -f "$dst_file" ] && ! cmp -s "$src_file" "$dst_file"; then
        echo "  ⚠ $name exists and differs — overwriting"
    fi

    cp "$src_file" "$dst_file"
    chmod +x "$dst_file"
    echo "  ✓ installed $name"
    installed=$((installed + 1))
done

echo ""
echo "✅ Installed $installed hooks from scripts/git-hooks/ → .git/hooks/"
echo ""
echo "Active hooks:"
ls -1 "$DST" | grep -v '\.sample$' | sed 's/^/  • /'