# ADR-0004: Validation-First Workflow

**Status**: ✅ Accepted · **Date**: 2026-06-18 · **Author**: Sascha (with Hermes)

---

## Context

After Phase 6 (L2A Runtime), I declared success based on ad-hoc smoke
tests. The smoke tests were:
- Inconsistent (different lengths each time)
- Not reproducible (relied on memory of what to test)
- Skipped edge cases (Unicode, special chars, empty JSON, malformed JSON)
- Not part of any CI/automation

When I ran an actual comprehensive test suite (`scripts/agent/test-suite.sh`),
it caught **16 latent bugs** I had missed:

| Bug class | Examples |
|-----------|----------|
| **Orchestrator** | `emit_error` function called BEFORE defined → silent failure |
| **Test framework** | jq `//` operator treats `false` as null → false negatives |
| **Edge cases** | Empty JSON, malformed JSON, missing tool field all returned empty stdout |
| **Path traversal** | Worked in shell but I hadn't verified the orchestrator path |

User feedback after Phase 6: *"validiere immer nach solchen großen schritten das ist fundermental"*
— validation after big steps is fundamental, not optional.

## Decision

We established a **Validation-First Workflow**:

1. **`scripts/agent/test-suite.sh`** — comprehensive Bash test runner with:
   - 4 categories: Functional (F), Security (S), Edge cases (E), Regression (R)
   - 43 individual tests, ~3 second runtime
   - Color output, fail/pass/skip counters, exit codes
   - Selectable categories via `--tool=regression` etc.

2. **`scripts/gate-check.sh` Section 6** — runs the regression subset of
   the test suite on every `git push`. If tests fail, push is blocked.

3. **Workflow rule** — every phase ends with `bash scripts/agent/test-suite.sh`
   and a 100%-pass result before commit.

### Why Bash, not Python/pytest/etc.

- Zero new dependencies (bash + jq already on the system)
- Same language as the code under test (less context-switching)
- L2A agents can run it (it's part of the runtime we just built)
- Same tool runs in pre-push hook AND manually

### Why 43 tests, not 1000?

- Coverage proportional to risk — Level 2 writes are highest risk
- Each test maps to a specific failure mode
- Test count is a means, not an end

## Test Suite Architecture

```
test-suite.sh
├── F. Functional    (7 tests)   — happy path works
├── S. Security      (13 tests)  — guards refuse appropriately
├── E. Edge cases    (7 tests)   — boundary conditions
└── R. Regression    (16 tests)  — Phase 1-5 still intact
                              ↑
                              └── runs from gate-check Section 6
```

### Key design choices

#### 1. `local` not used for success/failure state

Initial v1 used `local success=$(...)` which had a subtle shadowing issue.
v2 uses module-level `$PASS`/`$FAIL`/`$SKIP` counters instead.

#### 2. `get_field` checks type, not just `//`

```bash
# WRONG — `//` triggers on `false` too:
get_field '.success // "missing"'   # returns "missing" when success=false!

# RIGHT — explicit type check:
get_field 'if (.success | type) == "null" then "missing" else .success end'
```

This is a jq gotcha that bit us hard in v1.

#### 3. `--tool=` filter for selective runs

```bash
bash scripts/agent/test-suite.sh                  # full
bash scripts/agent/test-suite.sh --tool=regression # 16 fast tests
bash scripts/agent/test-suite.sh --tool=security   # 13 security-only
```

#### 4. Cleanup on exit via `trap`

```bash
TEST_TMP=$(mktemp -d ...)
trap 'rm -rf "$TEST_TMP"' EXIT
```

No leftover test artifacts even on test failure.

### Bugs found during v1 testing

The first run of the test suite (v1) found 16 bugs. After fixes in v2,
all 43 pass. The bugs fell into:

| Bug | Found in test | Fix |
|-----|---------------|-----|
| `emit_error` called before defined | S11, S12, S13 | Moved function definitions above parse |
| jq `//` triggers on `false` | S1-S13 (all!) | Type check via `if (.x \| type) == "null"` |
| Test framework reported correct JSON as wrong | All Security tests | Removed `local` shadowing, direct var access |
| Empty content not validated | S12 | Added check in write_file |
| Path with spaces not tested | E3 | Added test |
| Special chars not JSON-escaped | E4 | Used `jq -n --arg` to build JSON |
| KDL validation not symmetric | F4, S7 | (already correct, but test was wrong) |

### Integration with gate-check

```bash
check_l2a_tests() {
    bash "$ROOT/scripts/agent/test-suite.sh" --tool=regression \
        >/tmp/l2a-test-output.log 2>&1
    if [ $? -eq 0 ]; then
        pass "L2A regression tests"
    else
        fail "L2A regression tests FAILED"
        tail -30 /tmp/l2a-test-output.log
    fi
}
```

This means every push validates that Phase 1-6 still work. If a
refactor breaks something, the push is blocked.

### Avoiding recursion

`gate-check.sh` calls `test-suite.sh` (regression mode). `test-suite.sh`
R1 used to verify `gate-check` passes — this caused infinite recursion.
Fix: R1 now just checks `gate-check.sh` exists and has the expected
checks, without actually running it.

## Consequences

### Positive

- Phase-end bugs now caught BEFORE commit (Phase 7 caught 16 latent bugs)
- `git push` automatically validates Phase 1-6 regression
- Test suite runs in ~3 seconds — fast feedback loop
- User can run individual categories (`--tool=security`) for targeted debugging
- Same tool used in 3 contexts: pre-push hook, manual run, agent execution

### Negative

- Tests must be maintained alongside code (no free lunch)
- Bash test framework has quirks (jq `//`, `local` shadowing)
- Pre-push hook now takes ~5 seconds instead of <1

### Follow-ups

- **Phase 8**: Add AGS widget tests (need AGS running, harder to automate)
- **Phase 9**: Add Nix flake dry-run as test (slow but high-value)
- **Phase 10**: Coverage report (% of scripts/ paths covered by tests)

## Lessons Learned

1. **Ad-hoc smoke tests are not validation.** They miss edge cases.
2. **jq `//` is a footgun for boolean fields.** Always check type.
3. **Function definition order matters in bash.** Define before use, or
   the function silently doesn't exist and you get "command not found".
4. **Recursive calls hide in plain sight.** A/B calls B/A is bad.
5. **User-driven "validate always" is a great forcing function.**
   Without it, validation gets deferred indefinitely.

## References

- `scripts/agent/test-suite.sh` — the suite (43 tests)
- `scripts/gate-check.sh` Section 6 — integration
- ADR-0002 — L2A Runtime (what we now validate)
- ADR-0001 — Cleanup (what regression tests protect)