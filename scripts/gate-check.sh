#!/usr/bin/env bash
# ==============================================================================
#  🌌 BALONIX SECURITY GATE — Pre-Push & Pre-Commit Check
# ==============================================================================
#  Checks before git push:
#    1. No hardcoded `/home/USERNAME` paths in public tracked files (Ring 1–3)
#    2. No secrets/tokens/creds leaked into tracked files
#    3. Ring-1 (`platform/*.nix`) isolation check (no Ring-3 UI/configs imports)
#    4. Template system (radius, font) is generated and up to date
#    4. Git branch safety (not pushing alpha→main without confirmation)
#    5. Nix flake check (optional dry-run)
#    6. Rust: cargo fmt --check, cargo clippy -D warnings, unit + engine tests
#       (die Live-Desktop-Golden-Suite läuft bewusst NICHT im Gate)
# ==============================================================================
#  Usage:
#    ./scripts/gate-check.sh              # Full gate check
#    ./scripts/gate-check.sh --quick       # Skip nix check
#    ./scripts/gate-check.sh --push-hook   # Pre-push hook mode (no questions)
# ==============================================================================

set -euo pipefail

readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly BALONIX_ROOT="$(dirname "$SCRIPT_DIR")"
readonly RED='\033[0;31m'
readonly GREEN='\033[0;32m'
readonly YELLOW='\033[1;33m'
readonly CYAN='\033[0;36m'
readonly BOLD='\033[1m'
readonly NC='\033[0m'  # No Color

# Counters
PASS=0
FAIL=0
WARN=0

# Only auto-fail real pushes; in quick mode we warn
QUICK=false
PUSH_HOOK=false

while [[ $# -gt 0 ]]; do
    case "$1" in
        --quick)   QUICK=true; shift ;;
        --push-hook) PUSH_HOOK=true; QUICK=true; shift ;;
        *) shift ;;
    esac
done

# ─── Helpers ─────────────────────────────────────────────────────────────────

# Vollständiges Protokoll mitschreiben: ein roter Lauf darf nie wieder
# unerklärbar sein, weil die Ausgabe beschnitten wurde.
GATE_LOG_DIR="${BALONIX_ROOT}/state/runtime"
mkdir -p "$GATE_LOG_DIR"
GATE_LOG="${GATE_LOG_DIR}/gate.log"
exec > >(tee -a "$GATE_LOG") 2>&1
echo ""
echo "════ gate run $(date -Is) ════"

pass() { PASS=$((PASS+1)); echo -e "  ${GREEN}✓${NC} $1"; }
fail() { FAIL=$((FAIL+1)); echo -e "  ${RED}✗${NC} $1"; }
warn() { WARN=$((WARN+1)); echo -e "  ${YELLOW}⚠${NC} $1"; }
info() { echo -e "  ${CYAN}→${NC} $1"; }
divider() { echo ""; echo -e "${BOLD}$1${NC}"; echo "─────────────────────────────────────────────────────"; }

summary() {
    echo ""
    echo -e "${BOLD}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"
    echo -e "  ${GREEN}✓${NC} Pass: $PASS  ${RED}✗${NC} Fail: $FAIL  ${YELLOW}⚠${NC} Warn: $WARN"
    echo -e "${BOLD}━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━${NC}"

    if [ "$FAIL" -gt 0 ]; then
        echo -e "\n${RED}${BOLD}❌ SECURITY GATE FAILED${NC}"
        echo -e "  Fix the errors above or use --quick to bypass (not recommended)."
        echo -e "  Vollständiges Protokoll: ${GATE_LOG}"
        exit 1
    else
        echo -e "\n${GREEN}${BOLD}✅ SECURITY GATE PASSED${NC}"
        echo -e "  Protokoll: ${GATE_LOG}"
    fi
}

# ─── 1. Hardcoded Path Check ────────────────────────────────────────────────

check_hardcoded_paths() {
    divider "🔍  1. Hardcoded Path Check"

    local patterns=("/home/USERNAME" "/home/sascha" "/home/balo" "<HOSTNAME>")
    local skip_dirs=("settings/" "configs/matugen/generated/" ".git/" "result*" "target/")
    local found=0

    # Build find exclusion args
    local find_args=( "$BALONIX_ROOT" -type f )
    for dir in "${skip_dirs[@]}"; do
        find_args+=( -not -path "*/$dir*" )
    done

    for pattern in "${patterns[@]}"; do
        while IFS= read -r -d '' file; do
            # Skip gate-check.sh itself, CI workflow pattern definitions, and historical leak-remediation ADR
            [[ "$file" == *"scripts/gate-check.sh" ]] && continue
            [[ "$file" == *".github/workflows/ci.yml" ]] && continue
            [[ "$file" == *"docs/adr/0005-leak-remediation.md" ]] && continue
            # Only check tracked files
            if git -C "$BALONIX_ROOT" ls-files --error-unmatch "$file" &>/dev/null; then
                if grep -Fq "$pattern" "$file" 2>/dev/null; then
                    echo -e "  ${RED}✗${NC} $file contains '${pattern}'"
                    found=$((found+1))
                fi
            fi
        done < <(find "${find_args[@]}" -print0 2>/dev/null || true)
    done

    # Also check for patterns like `username = "balo"` in tracked files under system/
    if grep -rn 'username\s*=\s*"balo"' "$BALONIX_ROOT/system/" 2>/dev/null; then
        fail "system/ contains hardcoded username 'balo'"
        found=$((found+1))
    fi

    # ADR-0018 Ring-1 boundary: platform/**/*.nix must never import Ring-3 UI/configs
    local ring1_leaks
    ring1_leaks=$(grep -rnE '(experience/|configs/)' "$BALONIX_ROOT/platform/" --include='*.nix' 2>/dev/null || true)
    if [ -n "$ring1_leaks" ]; then
        echo -e "  ${RED}✗ RING-1 BOUNDARY VIOLATION${NC}: platform/*.nix references Ring-3 paths:"
        echo "$ring1_leaks" | sed 's/^/      /'
        found=$((found+1))
    fi

    if [ "$found" -eq 0 ]; then
        pass "No hardcoded personal paths or Ring-1 leaks found in tracked files"
    else
        fail "$found boundary/path violation(s) found in tracked files — clean before pushing"
    fi
}

# ─── 2. Secret / Token Leak Check ────────────────────────────────────────────

check_secrets_leak() {
    divider "🔒  2. Secret & Token Leak Check (Grundregel #0 & #3)"

    local found=0

    # Grundregel #0: settings/secrets/ must NOT contain plaintext secrets on disk
    if [ -d "$BALONIX_ROOT/settings/secrets" ]; then
        local secret_files
        secret_files=$(find "$BALONIX_ROOT/settings/secrets" -type f ! -name '.gitkeep' ! -name 'README*' 2>/dev/null || true)
        if [ -n "$secret_files" ]; then
            echo -e "  ${RED}✗ GRUNDREGEL #0 VIOLATION${NC}: Plaintext files found in settings/secrets/ on disk:"
            while IFS= read -r sf; do
                echo -e "      ${RED}→${NC} $sf"
                found=$((found+1))
            done <<< "$secret_files"
            fail "Secrets must ONLY live in level0-secrets/agenix/*.age (encrypted). Never place plaintext in settings/secrets/!"
        fi
    fi

    # Check for stray .env files anywhere in repo (only .env.example and niri_idle.env allowed)
    local env_files
    env_files=$(find "$BALONIX_ROOT" -maxdepth 4 \( -name "*.env" -o -name ".env" \) 2>/dev/null | grep -v -E '(\.env\.example|configs/niri/niri_idle\.env)' || true)
    if [ -n "$env_files" ]; then
        echo -e "  ${RED}✗ UNENCRYPTED .ENV FILE${NC} on disk:"
        while IFS= read -r ef; do
            echo -e "      ${RED}→${NC} $ef"
            found=$((found+1))
        done <<< "$env_files"
        fail "Unencrypted .env files detected. Use agenix in level0-secrets/ instead."
    fi

    # Grundregel #3 High-Signal Regex Scanner across code & config files
    local secret_regex='(password|passwd|secret|credential|api[_-]?key|token)[[:space:]]*[=:][[:space:]]*['\''"][^'\''"$]{2,}|BEGIN[[:space:]].*PRIVATE[[:space:]]KEY|AKIA[0-9A-Z]{16}|sk-[a-zA-Z0-9]{32,}|ghp_[a-zA-Z0-9]{36}|gho_[a-zA-Z0-9]{36}|github_pat_[a-zA-Z0-9_]{82}|AIza[0-9A-Za-z_-]{35}'

    # Scan tracked files AND untracked non-ignored files on disk
    while IFS= read -r file; do
        [ -f "$file" ] || continue

        # Skip binary, docs, age, git, and scanner scripts
        case "$file" in
            *.git*|*.png|*.jpg|*.jpeg|*.gif|*.webp|*.mp4|*.wav|*.ogg|*.woff*|*.ttf|*.otf|*.age|*.lock|*.md|docs/*) continue ;;
            scripts/gate-check.sh|scripts/git-hooks/*|.agents/plugins/balonixos/scripts/secret_scan.sh|scripts/agent/test-suite.sh|scripts/agent/write_file.sh) continue ;;
            system/llm-agent/orchestrator/src/*) continue ;;
        esac

        local matches
        matches=$(grep -nE "$secret_regex" "$file" 2>/dev/null || true)
        if [ -n "$matches" ]; then
            echo -e "  ${RED}✗ SECRET LEAK DETECTED${NC} in $file:"
            echo "$matches" | head -3 | sed 's/^/      /'
            found=$((found+1))
        fi
    done < <(git -C "$BALONIX_ROOT" ls-files -c -o --exclude-standard 2>/dev/null || true)

    if [ "$found" -eq 0 ]; then
        pass "No plaintext secrets detected (Grundregel #0 & #3 verified)"
    else
        fail "$found secret violation(s) detected — secrets must be encrypted via agenix!"
    fi
}

# ─── 3. Git Status Check ────────────────────────────────────────────────────

check_git_status() {
    divider "📦  3. Git Status Check"

    cd "$BALONIX_ROOT"

    # Check for untracked files that should be in .gitignore
    local untracked_setting
    untracked_setting=$(git ls-files --others --exclude-standard | grep -c 'settings/' || true)
    if [ "$untracked_setting" -gt 0 ]; then
        warn "$untracked_setting untracked file(s) in settings/ (expected — gitignored)"
    fi

    # Check for dirty Ring 1 (platform/) and Ring 2 (system/profiles/flake.nix) files
    local dirty_r1
    dirty_r1=$(git diff --name-only | grep -c -E '^platform/' || true)
    if [ "$dirty_r1" -gt 0 ]; then
        warn "$dirty_r1 Ring 1 file(s) modified (platform/ — boot & disk foundation)"
        git diff --name-only | { grep -E '^platform/' || true; } | while IFS= read -r f; do
            echo -e "     ${YELLOW}🛡️${NC} $f"
        done
    fi

    local dirty_r2
    dirty_r2=$(git diff --name-only | grep -c -E '^(system/|profiles/|flake\.nix|\.gitignore|LICENSE)' || true)
    if [ "$dirty_r2" -gt 0 ]; then
        info "$dirty_r2 Ring 2 / core file(s) modified (system/, profiles/, flake.nix)"
        git diff --name-only | { grep -E '^(system/|profiles/|flake\.nix)' || true; } | while IFS= read -r f; do
            echo -e "     ${YELLOW}📝${NC} $f"
        done
    fi

    # Check branch
    local branch
    branch=$(git rev-parse --abbrev-ref HEAD)
    info "Active branch: $branch"

    if [ "$branch" = "main" ] || [ "$branch" = "master" ]; then
        warn "Pushing to $branch — sure you want stable?"
    fi

    pass "Git status scanned"
}

# ─── 4. Template System Check ───────────────────────────────────────────────

check_templates() {
    divider "🎨  4. Template Validation"

    cd "$BALONIX_ROOT"

    # Check font.conf exists
    if [ -f "configs/font.conf" ]; then
        local font
        font=$(grep '^FONT=' configs/font.conf | cut -d'=' -f2)
        info "font.conf: FONT=$font"
        pass "font.conf found"
    else
        fail "font.conf not found!"
    fi

    # Check that all .src.* templates have a generated counterpart
    local missing=0
    while IFS= read -r -d '' src; do
        local out="${src/.src/}"
        if [ ! -f "$out" ]; then
            echo -e "  ${RED}✗${NC} Missing generated: $out (from $src)"
            missing=$((missing+1))
        fi
    done < <(find "$BALONIX_ROOT/configs" -name '*.src.css' -o -name '*.src.rasi' -o -name '*.src.kdl' -print0 2>/dev/null || true)

    if [ "$missing" -eq 0 ]; then
        pass "All templates have generated output files"
    else
        fail "$missing template(s) need generation — run ./scripts/set_font.sh (balo-engine theme)"
    fi
}

# ─── 5. Nix Flake Check ─────────────────────────────────────────────────────

check_nix() {
    divider "❄️  5. Nix Flake Check"

    if ! command -v nix &>/dev/null; then
        warn "nix not installed — skipping flake check"
        return
    fi

    if $QUICK; then
        info "Skipping nix check (--quick mode)"
        return
    fi

    # Dry-run build
    cd "$BALONIX_ROOT"
    if nix build .#nixosConfigurations.desktop.config.system.build.toplevel --dry-run 2>&1; then
        pass "Nix dry-run build succeeded"
    else
        fail "Nix dry-run build failed — run 'nix flake check' to see details"
    fi
}

# ─── 6. L2A Test Suite (Phase 7) ─────────────────────────────────────────────

check_l2a_tests() {
    divider "🤖  6. L2A Test Suite"

    local suite="$BALONIX_ROOT/scripts/agent/test-suite.sh"
    if [ ! -x "$suite" ]; then
        warn "L2A test suite not found at $suite — skipping"
        return
    fi

    local runtime_dir="${XDG_RUNTIME_DIR:-/tmp/balonix-runtime-$(id -u)}"
    mkdir -p -m 700 "$runtime_dir"
    local test_log
    test_log=$(mktemp "${runtime_dir}/l2a-test-output.XXXXXX.log")

    # Run in regression-only mode for speed (gate-check shouldn't run destructive tests)
    if bash "$suite" --tool=regression >"$test_log" 2>&1; then
        pass "L2A regression tests (Phase 6 still intact)"
    else
        fail "L2A regression tests FAILED — see $test_log"
        tail -30 "$test_log" | while IFS= read -r line; do
            echo "      $line"
        done
    fi
    rm -f "$test_log" 2>/dev/null || true
}

# ─── 7. Rust: Formatierung, Lint, Unit- & Engine-Tests ──────────────────────
#
# Bewusst OHNE `--test golden_intents`: diese Suite enthält Live-Desktop-Fälle
# (Fenster öffnen/arrangieren, wlsunset, Theme). Ein Gate, das bei jedem Push
# echte Anwendungen anfasst, ist kein Gate, sondern ein Risiko — die 13
# #[ignore]-Tests bleiben manuell (`cargo test -- --ignored`).
# Die Zahl in der Erfolgsmeldung wird gezählt, nicht behauptet (vorher stand
# dort "13 unit + golden intent tests", real waren es 141).

# Ein Aufrufer für cargo, egal ob im PATH oder nur im Flake-DevShell.
rust_cargo() {
    local root="$1"
    shift
    if command -v cargo >/dev/null 2>&1; then
        cargo "$@"
    else
        nix develop "$root" --command cargo "$@"
    fi
}

check_rust() {
    divider "🦀  7. Rust: fmt · clippy · unit + engine tests"

    local dir="$BALONIX_ROOT/system/llm-agent/orchestrator"
    if [ ! -f "$dir/Cargo.toml" ]; then
        fail "Cargo.toml fehlt unter $dir — Rust-Prüfungen können nicht laufen"
        return
    fi
    if ! command -v cargo >/dev/null 2>&1 && ! command -v nix >/dev/null 2>&1; then
        fail "weder cargo noch nix verfügbar — Rust-Prüfungen können nicht laufen"
        return
    fi

    # 7a. Formatierung — sonst schreibt jeder Agent seinen eigenen Stil.
    if ( cd "$dir" && rust_cargo "$BALONIX_ROOT" fmt --all --check >/dev/null 2>&1 ); then
        pass "cargo fmt --check"
    else
        fail "Formatierung weicht ab — im Orchestrator 'cargo fmt --all' ausführen"
    fi

    # 7b. Lint als Fehler, nicht als Rauschen.
    if ( cd "$dir" && rust_cargo "$BALONIX_ROOT" clippy --all-targets -- -D warnings >/dev/null 2>&1 ); then
        pass "cargo clippy --all-targets -D warnings"
    else
        fail "Clippy-Befunde — 'cargo clippy --all-targets' im Orchestrator ansehen"
    fi

    # 7c. Tests. Beide Modellports werden auf einen geschlossenen Port gelegt, damit die
    # Suite deterministisch bleibt: mit erreichbarem Embedding-Worker antwortet ein
    # weiteres Modell mit, und die Laufzeit schwankt stark (für sechs Tests gemessen:
    # 15 s ohne, 124 s mit Worker). Der Chat-Port ist zusätzlich wichtig, weil ein halb
    # gestorbener Server Verbindungen annimmt, aber nie antwortet — dann lief die Suite
    # 11 Minuten bei 0 % CPU. Das Gate prüft die Routing-Logik — das Modell selbst
    # prüft `balo_engine/match.py --bench`.
    local out
    if out=$( cd "$dir" && BALONIX_EMBEDDING_PORT=1 BALONIX_CHAT_PORT=1 \
              rust_cargo "$BALONIX_ROOT" test --lib --tests -- --test-threads=1 2>&1 ); then
        local n
        n=$(printf '%s\n' "$out" | grep -oE '[0-9]+ passed' | awk '{s+=$1} END {print s+0}')
        pass "Rust unit + integration tests (${n} Tests, Live-Desktop-Suite via #[ignore] ausgenommen)"
    else
        fail "Rust-Tests FAILED — 'BALONIX_EMBEDDING_PORT=1 BALONIX_CHAT_PORT=1 cargo test --lib --tests' im Orchestrator"
        printf '%s\n' "$out" | tail -20 | sed 's/^/      /'
    fi
}

# ─── 8. Anti-Hardcoding & Hardware Agnostic Linter ────────────────────────────

check_anti_hardcoding() {
    divider "🛡️  8. Anti-Hardcoding & Hardware Agnostic Linter"

    local violations=0
    local harness_src="$BALONIX_ROOT/system/llm-agent/orchestrator/src"

    # 1. Check for hardcoded monitor connector ports (DP-1, DP-2, etc.) in generic orchestration logic
    if grep -rnE '"(DP|HDMI|eDP|DVI)-[0-9]"' "$harness_src" 2>/dev/null; then
        fail "Found hardcoded monitor port names in Orchestrator Harness (use dynamic Niri outputs!)"
        violations=$((violations+1))
    fi

    # 2. Check for hardcoded hardware brands in perception sensor logic
    if grep -rnE '"Samsung' "$harness_src/harness/layer3_perception.rs" 2>/dev/null; then
        fail "Found hardcoded hardware brand in layer3_perception.rs (use dynamic wpctl sink discovery!)"
        violations=$((violations+1))
    fi

    # 3. Check for hardcoded user ID /run/user/1000 in rust harness
    if grep -rn '/run/user/1000' "$harness_src" 2>/dev/null; then
        fail "Found hardcoded '/run/user/1000' in Orchestrator Harness (use get_user_runtime_dir!)"
        violations=$((violations+1))
    fi

    # 4. Check for hardcoded repo path 'balonixOS/' in harness layers
    if grep -rnE 'join\("balonixOS/' "$harness_src" 2>/dev/null; then
        fail "Found hardcoded 'balonixOS/' repo path (use resolve_balonix_root!)"
        violations=$((violations+1))
    fi

    # 5. Hartkodierte deutsche Nutzertexte: i18n-Ratchet über die Baseline.
    local i18n_out
    if i18n_out=$(python3 "$BALONIX_ROOT/scripts/quality/i18n_lint.py" 2>&1); then
        echo "  $i18n_out"
    else
        fail "Hartkodierte deutsche Nutzertexte: $(echo "$i18n_out" | tr '\n' ' ' | cut -c1-200)"
        violations=$((violations+1))
    fi

    if [ "$violations" -eq 0 ]; then
        pass "Hardware Agnostic & Anti-Hardcoding Guard verified (0 hardcoded devices/ports/paths)"
    else
        fail "$violations anti-hardcoding violation(s) detected!"
    fi
}

check_catalog() {
    echo -e "${CYAN}▶ Aktions-Katalog (ADR-0010)${NC}"
    local output
    if output=$(python3 "$BALONIX_ROOT/scripts/check_catalog.py" 2>&1); then
        pass "Aktions-Katalog gültig — ${output}"
    else
        fail "Aktions-Katalog ungültig — $(echo "$output" | tr '\n' ' ' | cut -c1-200)"
    fi

    # Der Semantik-Index (Stufe `match`) muss per SHA-256 exakt zum Katalog passen.
    # Ist das getrackte Distro-Bundle (`system/llm-agent/data/intent-index.*`) vorhanden,
    # wird Drift hart geblockt, damit keine veralteten Vektoren an Nutzer ausgeliefert werden.
    local index_check="$BALONIX_ROOT/system/llm-agent/balo_engine/match.py"
    if [ -f "$index_check" ]; then
        if [ -f "$BALONIX_ROOT/system/llm-agent/data/intent-index.json" ]; then
            if python3 "$index_check" --distro-check --quiet >/dev/null 2>&1; then
                pass "Distro-Semantik-Index synchron mit catalog.json (SHA-256 geprüft)"
            else
                fail "Distro-Semantik-Index driftet von catalog.json — 'python3 system/llm-agent/balo_engine/match.py --build --sync-distro' ausführen"
            fi
        fi
        if python3 "$index_check" --check --quiet >/dev/null 2>&1; then
            pass "Lokaler Semantik-Index aktuell (Stufe match, SHA-256 geprüft)"
        else
            warn "Lokaler Semantik-Index veraltet — 'python3 system/llm-agent/balo_engine/match.py --build --sync-distro'"
        fi
    fi
}

# ─── 8. Intent-Scoreboard (Verhalten, nicht Format) ─────────────────────────
#
# Prüft die Vollständigkeitsregel (ADR-0015) gegen 507 gesäte Äußerungen.
# Ein Fehlgriff auf einer verneinten Anweisung ist ein Sicherheitsfehler, keine
# Kennzahl — deshalb ist das hier ein Tor und kein Bericht.

check_intent_scoreboard() {
    divider "🧠  8. Intent-Scoreboard (Verneinung · Frage · Tippfehler)"

    local bench="$BALONIX_ROOT/scripts/bench/scoreboard.py"
    if [ ! -f "$bench" ]; then
        fail "Scoreboard fehlt: $bench"
        return
    fi

    local out
    if out=$(python3 "$bench" --check-only 2>&1); then
        pass "Scoreboard grün — negation 0 Fehlgriffe, exact ≥ 85 %"
    else
        fail "Scoreboard-Schwelle verletzt — siehe docs/benchmarks/intent-accuracy.md"
        printf '%s\n' "$out" | tail -20 | sed 's/^/      /'
    fi
}

# ─── 9. Python Unit Tests & Settings/i18n Audits ─────────────────────────────

check_python_tests() {
    divider "🐍  9. Python Unit Tests & Settings/i18n Audits"

    if ! command -v python3 &>/dev/null; then
        fail "python3 fehlt — Python-Prüfungen können nicht laufen"
        return
    fi

    local test_dir="$BALONIX_ROOT/tests/python"
    if [ -d "$test_dir" ]; then
        local py_out
        if py_out=$(cd "$BALONIX_ROOT" && python3 -m unittest discover -s tests/python -p "test_*.py" -v 2>&1); then
            local n
            n=$(printf '%s\n' "$py_out" | awk '/Ran [0-9]+ test/{val=$2} END{print val+0}')
            pass "Python unit tests (${n:-0} Tests)"
        else
            fail "Python unit tests FAILED"
            printf '%s\n' "$py_out" | tail -20 | sed 's/^/      /'
        fi
    fi

    if [ -f "$BALONIX_ROOT/scripts/audit_settings.py" ]; then
        local audit_out
        if audit_out=$(python3 "$BALONIX_ROOT/scripts/audit_settings.py" 2>&1); then
            pass "Settings-Action-Audit gültig (alle Katalog-Aktionen verdrahtet)"
        else
            fail "Settings-Action-Audit FAILED"
            printf '%s\n' "$audit_out" | tail -15 | sed 's/^/      /'
        fi
    fi

    if [ -f "$BALONIX_ROOT/scripts/check_i18n.py" ]; then
        if python3 "$BALONIX_ROOT/scripts/check_i18n.py" >/dev/null 2>&1; then
            pass "Settings i18n DE/EN synchron"
        else
            fail "Settings i18n check FAILED — 'python3 scripts/check_i18n.py'"
        fi
    fi
}

# ─── 10. Astal TypeScript Unit Tests ─────────────────────────────────────────

check_astal_tests() {
    divider "🧩  10. Astal TypeScript Unit Tests"

    local ts_dir="$BALONIX_ROOT/tests/astal"
    if [ ! -d "$ts_dir" ]; then
        return
    fi

    if ! command -v node &>/dev/null; then
        warn "node nicht verfügbar — Astal-Unit-Tests übersprungen"
        return
    fi

    local ts_out
    if ts_out=$(cd "$BALONIX_ROOT" && node --test tests/astal/*.test.ts 2>&1); then
        local n
        n=$(printf '%s\n' "$ts_out" | awk '/pass [0-9]+/{val=$NF} END{print val+0}')
        pass "Astal TypeScript unit tests (${n:-0} Tests)"
    else
        fail "Astal TypeScript unit tests FAILED"
        printf '%s\n' "$ts_out" | tail -20 | sed 's/^/      /'
    fi
}

# ─── Main ────────────────────────────────────────────────────────────────────

echo ""
echo -e "${BOLD}  🌌 BALONIX SECURITY GATE${NC}"
echo -e "  $(date '+%Y-%m-%d %H:%M:%S')"
echo ""

check_hardcoded_paths
check_secrets_leak
check_git_status
check_templates
check_nix
check_l2a_tests
check_rust
check_intent_scoreboard
check_anti_hardcoding
check_catalog
check_python_tests
check_astal_tests

summary