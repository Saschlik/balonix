# Contributing to BalonixOS

Contributions are welcome. BalonixOS is a declarative NixOS distribution combining Niri, AGS4/Astal (GTK4), Libadwaita, and a local Rust orchestrator (`balo`), so please follow the architectural boundaries and checks below before opening a pull request.

## Architecture & Repository Boundaries

1. **4-Level Isolation:**
   - Never commit plaintext secrets to `level0-secrets/` or anywhere else in Git.
   - Avoid modifying `platform/` (Level 1: boot, LUKS2, TPM2, Disko) unless your PR specifically targets platform infrastructure and clearly documents the impact.
   - Keep `~/balonixOS` hardware- and user-agnostic: never hardcode personal home paths (such as `/home/<username>`), monitor IDs, or machine UUIDs.
2. **UI/UX Convention (`border.width: 0`):**
   - AGS4/Astal widgets and GTK4 apps follow a borderless Material 3 design (`border: none` / `border.width: 0`). Represent active and hover states using surface brightness and Matugen accent contrast rather than outlines.
3. **Licensing & FOSS Compliance:**
   - Core OS modules, scripts, and the Rust orchestrator are licensed under **GPL-3.0**.
   - Audio impulse responses, fonts, and visual assets must use recognized open-source (`GPL-3.0`, `MPL-2.0`, `MIT`, `LGPL`, `OFL`) or public-domain (`CC0`) licenses. Do not submit proprietary binaries or extracted proprietary drivers.

## Local Verification

Run these checks locally before submitting a pull request:

```bash
# 1. Static hygiene, secret scan, Ring-1 boundary & Rust checks
bash scripts/gate-check.sh --quick

# 2. Hermetic Nix flake validation
nix flake check --no-build

# 3. Rust orchestrator tests (offline/deterministic mode)
cd system/llm-agent/orchestrator
BALONIX_EMBEDDING_PORT=1 BALONIX_CHAT_PORT=1 \
  cargo test --lib --test engine_tests --test feedback_memory_tests -- --test-threads=1
```

If you use Nix without global `cargo` on your `PATH`, wrap Cargo commands with `nix develop . --command ...`.

## Commit Style

Please write commit messages in English following [Conventional Commits](https://www.conventionalcommits.org/):

```text
feat(experience): add timer pill state sync
fix(orchestrator): tighten write-fence symlink canonicalization
docs(readme): clarify flake module inputs
```
