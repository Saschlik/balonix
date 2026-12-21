# ADR-0002: Local Level 2 Agent — Runtime Implementation

**Status**: ✅ Accepted · **Date**: 2026-06-18 · **Author**: Sascha (with Hermes)

---

## Context

`docs/agent-architecture.md` (Phase 4) defined what the Local Level 2
Agent (L2A) *should* do. `settings/agent-tools/registry.json` described
the *tool surface*. But there was no actual runtime — no script that
parsed an LLM tool call and dispatched to a real validator/writer.

Concrete blockers:
- Hermes/Ollama could only *describe* what to change, not apply it
- `settings/agent-manifest.md` was aspirational, not enforceable
- The tool registry was a JSON document, not a callable API
- There was no way to safely write a `settings/*.nix` file with validation
- There was no allow-list enforcement for script execution

## Decision

We built a minimal **Bash + jq orchestrator** that runs on the user's
local machine, accepts JSON tool calls via stdin, and dispatches to
specialized scripts. The MVP ships in Phase 6 with these pieces:

```
scripts/agent/
├── orchestrator.sh    ← JSON dispatcher (LLM-facing entry point)
├── write_file.sh      ← Level-2 file writer with nix/kdl validation
├── run_script.sh      ← Allow-listed script runner with rate-limit
└── rebuild.sh         ← nixos-rebuild wrapper with confirm + dry-run
```

### Why Bash + jq, not Python/Rust/Go?

- **Zero new dependencies** — bash, jq, nix are already on the system
- **Trivial to audit** — the entire security surface is grep-readable
- **Hermes-style** — matches the agent runtime the user already runs
- **Easy to extend** — adding a tool = adding a function to orchestrator.sh

The orchestrator emits JSON `{"success": bool, "stdout": ..., "stderr": ...}`
for LLM consumption. Ollama's function-calling format maps 1:1 to this.

### Key Design Decisions

#### 1. Validation-before-write (write_file.sh)

We validate content against `nix-instantiate --parse` or `niri validate -c`
**on a temp file first**, then write the real path only on success.

Earlier draft wrote-then-validated (cleaner-looking code) but left orphan
files on syntax errors. Caught by smoke test, fixed.

#### 2. Backup-before-overwrite (write_file.sh)

Every successful overwrite creates `${path}.agent-backup.${timestamp}`.
Lets the user `mv` it back if the change is wrong. Backups are NOT
auto-cleaned (that's a future cron job).

#### 3. Allow-list, not deny-list (run_script.sh)

The default policy is **deny**. Every script the L2A can run must be
explicitly listed in `registry.json` with its allowed args.

#### 4. Rate-limit on side-effects (run_script.sh: 5/min, rebuild.sh: 1/15min)

Prevents infinite loops or runaway agents. Implementation is a simple
file at `settings/agent-tools/.rate-limit` (line per invocation, time prefix).
NOT cryptographically secure — an attacker with FS write could clear it.
That's acceptable: the agent has no secrets to protect anyway.

#### 5. JSON tool-call format

```json
{
  "tool": "write_file",
  "args": {
    "path": "settings/personal.nix",
    "content": "{ config, ... }: { ... }"
  }
}
```

Easy to construct in Ollama function-calling or Hermes tool calls.

### Smoke Tests

8 tests covering:
1. `list_tools` returns registry ✓
2. `manifest.read` returns 6051 bytes ✓
3. `write_file` REFUSES Level 1 (`system/`) ✓
4. `write_file` REFUSES Level 3 (`settings/secrets/`) ✓
5. `write_file` ACCEPTS Level 2 (`settings/agent-tools/`) ✓
6. `run_script` REFUSES non-allow-listed ✓
7. `write_file` invalid nix → no orphan file (validation-first design) ✓
8. `write_file` valid nix → file created ✓

Plus live test of `run_script(theme_ctl, toggle)` actually toggled
the theme — reverted manually after test.

### What's NOT in this MVP

- ❌ **Hermes/Ollama adapter** — orchestrator accepts JSON but no
  LLM-side integration yet. Hermes profile can already use this as
  a custom tool; Ollama needs function-calling wiring.
- ❌ **Concurrent agent safety** — single-threaded, no flock(2). Fine
  for one user; would need locking for multi-process agent.
- ❌ **Tool argument schemas** — args are untyped JSON. LLM could send
  wrong types. Future: JSON Schema validation per tool.
- ❌ **Backup rotation** — `.agent-backup.*` files accumulate forever.
  Future: `scripts/agent/cleanup-backups.sh` (90-day TTL).

## Consequences

### Positive

- L2A can now actually mutate settings/ files **safely** (validated)
- L2A can execute scripts with hard guardrails (allow-list + rate-limit)
- L2A can rebuild the system **without sudo prompts** (single confirm)
- All actions logged to `settings/agent-logs.md` for audit
- Smoke tests run in ~3 seconds — fast feedback loop

### Negative

- **Bash audit surface is real** — every script needs review
- **No rollback automation** — user must `mv` backup files manually
- **JSON error messages can leak ANSI codes** — minor UX issue
- **Tool registry is hand-edited** — no validator that schema-checks
  the allow_list paths actually exist

### Follow-ups

- Phase 7: Ollama function-calling adapter (`scripts/agent/ollama-adapter.sh`)
- Phase 8: AGS notification integration for rebuild results
- Phase 9: Hermes custom-tool registration
- Phase 10: Backup rotation policy

## References

- `scripts/agent/*.sh` — implementation
- `settings/agent-tools/registry.json` — allow-list
- `docs/agent-architecture.md` — overall design
- ADR-0001 — prior cleanup that made this possible