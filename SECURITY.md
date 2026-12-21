# Security Policy

## Scope

Security reports apply to the active development branches (`alpha`, `main`) of **BalonixOS**.

## Trust Boundaries (4-Level Architecture)

BalonixOS separates system responsibilities into four isolated layers:

- **Level 0 (`level0-secrets/`):** Encrypted `.age` files managed via `agenix`, decrypted into volatile RAM only at boot. Plaintext credentials must never enter Git.
- **Level 1 (`platform/`):** Immutable boot and storage foundation (Lanzaboote Secure Boot UKI, LUKS2, TPM2, Disko Btrfs). Must not import user-space UI or configs.
- **Level 2 (`system/`):** NixOS system modules, PipeWire, Polkit rebuild wrappers, and the Rust orchestrator (`balonixos-orchestrator`). Natural-language routing separates suggestion (`gemma-4-e2b` proposing `[ACTION:...]` tags) from execution (`SafetyCage::gate_post_llm_tool_call` in Rust).
- **Level 3 (`experience/`, `configs/`):** Unprivileged Wayland compositor configuration (Niri), AGS4/Astal shell, and GTK4/Libadwaita applications.

## Note on `balo-immune` (Vision Only)

Earlier `balo-immune` daemon prototypes were removed from the codebase so the repository carries no unused runtime code. The concept remains documented purely as a future vision note in [`docs/adr/0017-balo-immune-v2.md`](./docs/adr/0017-balo-immune-v2.md). Active security relies on NixOS immutability, LUKS2/TPM2, `SafetyCage`, the Write-Fence, and unprivileged Landlock sandboxing inside `balonixos-orchestrator`.

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately through **GitHub Security Advisories**:
1. Open the repository's **Security** tab.
2. Click **Advisories** -> **Report a vulnerability**.
3. Include:
   - Affected component and level (e.g., `balonixos-orchestrator`, `platform/`, `balo-immune v0`, `scripts/`).
   - Minimal reproduction steps or proof-of-concept.
   - Impact assessment and environment details (commit SHA / NixOS profile).

We aim to acknowledge reports promptly and coordinate fixes before public disclosure.
