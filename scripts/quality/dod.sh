#!/usr/bin/env bash
# ==============================================================================
# BalonixOS — Definition of Done (DoD) Quality Check (R-10, R-11)
# ==============================================================================
# Prüft vor Commit/Abschluss in einem Lauf:
#   1. Rust: cargo fmt --check, clippy -D warnings, Unit + Engine Tests
#   2. Quality Ratchet (python3 scripts/quality/ratchet.py --check)
#   3. Aktions-Katalog (python3 scripts/check_catalog.py)
#   4. Intent-Scoreboard (python3 scripts/bench/scoreboard.py)
#   5. Secret-Scan (.agents/plugins/balonixos/scripts/secret_scan.sh)
# ==============================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BALONIX_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
ORCH_DIR="$BALONIX_ROOT/system/llm-agent/orchestrator"

RED='\033[0;31m'
GREEN='\033[0;32m'
CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

# R-10: Cargo ist oft nur in nix develop verfügbar, nie still überspringen.
rust_cargo() {
    if command -v cargo >/dev/null 2>&1; then
        cargo "$@"
    elif command -v nix >/dev/null 2>&1; then
        nix develop "$BALONIX_ROOT" --command cargo "$@"
    else
        echo -e "${RED}✗ Weder cargo noch nix im PATH — R-10 verbietet Überspringen!${NC}" >&2
        return 1
    fi
}

echo -e "${BOLD}🏛  BalonixOS Definition of Done (DoD)${NC}"

echo -e "${CYAN}▶ 1/5 Rust (fmt · clippy · tests)${NC}"
(
    cd "$ORCH_DIR"
    rust_cargo fmt --all --check
    rust_cargo clippy --all-targets -- -D warnings
    BALONIX_EMBEDDING_PORT=1 BALONIX_CHAT_PORT=1 \
        rust_cargo test --lib --test engine_tests -- --test-threads=1
)
echo -e "${GREEN}✓ Rust grün${NC}"

echo -e "${CYAN}▶ 2/5 Quality Ratchet (R-01..R-12)${NC}"
python3 "$BALONIX_ROOT/scripts/quality/ratchet.py" --check

echo -e "${CYAN}▶ 3/5 Aktions-Katalog (ADR-0010)${NC}"
python3 "$BALONIX_ROOT/scripts/check_catalog.py"

echo -e "${CYAN}▶ 4/5 Intent-Scoreboard (ADR-0015)${NC}"
python3 "$BALONIX_ROOT/scripts/bench/scoreboard.py"

echo -e "${CYAN}▶ 5/5 Secret-Scan (Grundregel #0/#3)${NC}"
if [ -f "$BALONIX_ROOT/.agents/plugins/balonixos/scripts/secret_scan.sh" ]; then
    bash "$BALONIX_ROOT/.agents/plugins/balonixos/scripts/secret_scan.sh" "$BALONIX_ROOT"
else
    bash "$BALONIX_ROOT/scripts/gate-check.sh" --quick
fi

echo -e "\n${GREEN}${BOLD}✅ Definition of Done vollständig bestanden.${NC}"
