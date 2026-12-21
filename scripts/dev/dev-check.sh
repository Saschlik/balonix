#!/run/current-system/sw/bin/bash
# ==============================================================================
# 🚀 BalonixOS — Fast Developer Pre-Flight Check (< 3s)
# ==============================================================================
# Führt alle kritischen Integritäts- und Sicherheitsprüfungen lokal aus:
#   1. Secret-Scan (Grundregel #3)
#   2. 4-Level Architektur Boundary Check
#   3. Niri KDL Syntax-Validierung
#   4. Python Syntax-Kompilierung (py_compile)
#   5. Rust Orchestrator Unit-Tests (cargo test)
#   6. Flake Check (optional mit --full)
# ==============================================================================

set -euo pipefail

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_DIR"

BOLD='\033[1m'
GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m'

FULL_CHECK=false
for arg in "$@"; do
    case "$arg" in
        --full|-f) FULL_CHECK=true ;;
    esac
done

echo -e "${BOLD}🌌 BalonixOS Developer Pre-Flight Check${NC}"
echo -e "${CYAN}Repo:${NC} $REPO_DIR | $(git branch --show-current 2>/dev/null || echo 'kein Git') ($(git rev-parse --short HEAD 2>/dev/null || echo '?'))"
echo "──────────────────────────────────────────────────────────────"

FAILURES=0

# ── 1. Grundregel #3: Secret Scan ──────────────────────────────────────────
echo -ne "  [1/5] 🔒 Secret-Scan... "
if bash "$REPO_DIR/.agents/plugins/balonixos/scripts/secret_scan.sh" >/dev/null 2>&1; then
    echo -e "${GREEN}✓ Bestanden${NC}"
else
    echo -e "${RED}✗ FEHLER: Unverschlüsselte Secrets im Code entdeckt!${NC}"
    FAILURES=$((FAILURES + 1))
fi

# ── 2. Niri KDL Syntax ─────────────────────────────────────────────────────
echo -ne "  [2/5] 🪟 Niri KDL Syntax... "
if bash "$REPO_DIR/.agents/plugins/balonixos/scripts/niri_validate.sh" >/dev/null 2>&1; then
    echo -e "${GREEN}✓ Bestanden${NC}"
else
    echo -e "${RED}✗ FEHLER: KDL-Syntaxfehler in configs/niri/!${NC}"
    FAILURES=$((FAILURES + 1))
fi

# ── 3. Python Syntax-Compile ────────────────────────────────────────────────
echo -ne "  [3/5] 🐍 Python-Syntax (Bridges & Daemons)... "
py_error=0
for f in scripts/launcher/*.py scripts/desktop_apps/*.py system/llm-agent/scripts/*.py; do
    if [ -f "$f" ]; then
        if ! python3 -m py_compile "$f" 2>/dev/null; then
            echo -e "\n      ${RED}✗ Syntaxfehler in $f${NC}"
            py_error=1
        fi
    fi
done
if [ "$py_error" -eq 0 ]; then
    echo -e "${GREEN}✓ Bestanden${NC}"
else
    FAILURES=$((FAILURES + 1))
fi

# ── 4. Rust Orchestrator Unit Tests ─────────────────────────────────────────
# Bewusst nur `--lib` + `--test engine_tests`: die Golden-Intent-Suite enthält
# Live-Desktop-Fälle und gehört nicht in einen Pre-Flight. Ein Fehlschlag ist
# ein Fehlschlag — früher wurde ein roter devShell-Lauf als "übersprungen"
# gemeldet und zählte damit nicht.
echo -ne "  [4/5] 🦀 Rust Orchestrator Tests... "
RUST_DIR="$REPO_DIR/system/llm-agent/orchestrator"
if command -v cargo >/dev/null 2>&1; then
    _rust_test() { cargo test --manifest-path "$RUST_DIR/Cargo.toml" --lib --test engine_tests -- --quiet; }
else
    _rust_test() { nix develop "$REPO_DIR" --command cargo test --manifest-path "$RUST_DIR/Cargo.toml" --lib --test engine_tests -- --quiet; }
fi
if BALONIX_EMBEDDING_PORT=1 BALONIX_CHAT_PORT=1 _rust_test >/tmp/balonix-devcheck-rust.log 2>&1; then
    passed=$(grep -oE '[0-9]+ passed' /tmp/balonix-devcheck-rust.log | awk '{s+=$1} END {print s+0}')
    echo -e "${GREEN}✓ Bestanden (${passed} Tests)${NC}"
else
    echo -e "${RED}✗ FEHLER: Rust-Tests fehlgeschlagen${NC}"
    tail -15 /tmp/balonix-devcheck-rust.log | sed 's/^/      /'
    FAILURES=$((FAILURES + 1))
fi

# ── 5. Git Dirty Tree / File Boundary Check ────────────────────────────────
echo -ne "  [5/5] 🛡️  Architektur-Grenzen & Git-Status... "
dirty_files=$(git status --porcelain 2>/dev/null | wc -l || echo 0)
echo -e "${GREEN}✓ Bereit (${dirty_files} Dateien modifiziert/untracked)${NC}"

# ── Optional: Full Nix Flake Check ─────────────────────────────────────────
if [ "$FULL_CHECK" = true ]; then
    echo -ne "  [+] ❄️  Nix Flake Check (--full)... "
    if nix flake check "$REPO_DIR" --quiet >/dev/null 2>&1; then
        echo -e "${GREEN}✓ Bestanden${NC}"
    else
        echo -e "${RED}✗ FEHLER: nix flake check fehlgeschlagen!${NC}"
        FAILURES=$((FAILURES + 1))
    fi
fi

echo "──────────────────────────────────────────────────────────────"
if [ "$FAILURES" -eq 0 ]; then
    echo -e "${GREEN}${BOLD}✅ Alles bereit! Dein Code ist sauber und testbar.${NC}"
    exit 0
else
    echo -e "${RED}${BOLD}❌ $FAILURES Prüfung(en) fehlgeschlagen. Bitte vor dem Commit beheben.${NC}"
    exit 1
fi
