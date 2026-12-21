# 🤖 `scripts/agent/` — L2A Runtime (Legacy Bash Wrapper)

> *Legacy Local Agent Bash runtime. Accepts JSON tool calls, dispatches
> to specialized Bash scripts, validates syntax & allow-lists (retained for
> `scripts/agent/test-suite.sh` regressions).*

See [`../../docs/architecture/agent-spec.md`](../../docs/architecture/agent-spec.md) and [`../../docs/architecture/HYBRID_HARNESS_BLUEPRINT.md`](../../docs/architecture/HYBRID_HARNESS_BLUEPRINT.md) for the active Rust orchestrator architecture (`system/llm-agent/orchestrator/`).

---

## 📦 Scripts

| Script | Tool | Purpose |
|--------|------|---------|
| `orchestrator.sh` | (entry) | JSON dispatcher |
| `write_file.sh` | `write_file` | Write with nix/kdl validation & backup |
| `run_script.sh` | `run_script` | Execute allow-listed scripts (`~/balonix-personal/settings/agent-tools/registry.json`) |
| `rebuild.sh` | `rebuild` | `nixos-rebuild switch` with confirm + dry-run |
| `test-suite.sh` | (tests) | L2A regression & security suite (`gate-check.sh` Section 6) |

## 🚀 Quick Start (manual)

```bash
# List all available tools
echo '{"tool": "list_tools"}' | bash scripts/agent/orchestrator.sh | jq

# Read the agent manifest
echo '{"tool": "manifest.read"}' | bash scripts/agent/orchestrator.sh | jq -r .stdout

# Toggle the theme
echo '{"tool": "run_script", "args": {"script": "theme_ctl", "extra_args": ["toggle"]}}' \
    | bash scripts/agent/orchestrator.sh

# Write a Nix option to settings
echo '{"tool": "write_file", "args": {"path": "settings/personal.nix", "content": "..."}}' \
    | bash scripts/agent/orchestrator.sh

# Rebuild the system (1 per 15min)
echo '{"tool": "rebuild", "args": {"target": "desktop"}}' \
    | bash scripts/agent/orchestrator.sh
```

## 🔒 Safety Invariants (enforced)

| Invariant | How enforced |
|-----------|--------------|
| No writes outside personal `settings/` | `write_file.sh` path check |
| No reads from `level0-secrets/` / `settings/secrets/` | Level 0 boundary block |
| No arbitrary script execution | `run_script.sh` allow-list (`~/balonix-personal/settings/agent-tools/registry.json`) |
| Rate-limited side-effects | `.rate-limit` files |
| Nix syntax validated | `nix-instantiate --parse` |
| KDL syntax validated | `niri validate -c` |
| Rebuild requires confirm / Polkit | `rebuild.sh` stdin prompt |
| All actions logged | `~/balonix-personal/settings/agent-logs.md` *(local OS daemon only)* |

## 🧪 Smoke Tests

```bash
# Automated suite (run in gate-check.sh --quick):
bash scripts/agent/test-suite.sh --tool=regression
```

## 📋 Adding a New Tool

1. **Add the implementation** in `scripts/agent/<tool>.sh`
2. **Register it** in `~/balonix-personal/settings/agent-tools/registry.json` under the
   appropriate category (`read_only`, `write_settings`, `side_effects`)
3. **Wire it into `orchestrator.sh`** in the `case "$TOOL"` block
4. **Test** with `bash scripts/agent/test-suite.sh`
5. **Document** in this README and `docs/scripts-catalog.md`

Stand: November 2026 (Legacy Bash L2A Wrapper; Rust Harness in `system/llm-agent/orchestrator/`)