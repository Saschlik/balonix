# BalonixOS — Local Agent Specification

> *Contract for the on-device AI agent. This is what the agent is and
> is not allowed to do.*

## Status

**Produktiv aktiv** (Stand November 2026 — Rust-8-Schichten-Harness + `balo_engine` + Polkit-Rebuild; siehe ADR-0006, ADR-0009, ADR-0010, ADR-0013, ADR-0015, ADR-0017).

| Baustein | Stand | Ort |
|---|---|---|
| Rust Hybrid Harness **Balo** (`balonixos-orchestrator`, Schichten 3–8, `SafetyCage`, Talente) | **aktiv** | `system/llm-agent/orchestrator/` |
| Balo-Engine (Kontext, Type-into-Focus, MCP-Hub, Domänen) | **aktiv** (v0.2+) | `system/llm-agent/balo_engine/` |
| Intent-Kaskade `reflex` → `match` → `planner` → `llm` | **aktiv** (Vollständigkeitsregel ADR-0015) | `layer4_scheduler/`, `balo_engine/match.py` |
| Inferenz-Runtime (`llama-server` On-Demand, `ProtectHome=tmpfs`) | **aktiv** (`gemma-4-e2b` :8089, `embeddinggemma-2` :8090) | `system/llm-agent/runtime.nix` |
| Polkit-Rebuild & Takt-3-Write-Fence (`runuser` + `flock`) | **aktiv** (`settings/modules/**/*.nix`) | `system/security/rebuild.nix` |
| 11 deklarative Intent-Skills in `validator.rs` | **aktiv** | `orchestrator/src/validator.rs` |

## Identity

- **System-Entität (`Balo`):** Balo-Orchestrator (Rust-Harness & Safety-Router) + `embeddinggemma-2` + `gemma-4-e2b` + Kontext + Talente
- **Engine:** `llama-server` (`llama-cpp`), on-demand gestartet über `scripts/ai/balonix-llama-server.sh` (0 MB VRAM im Ruhezustand)
- **Communication with user:** via **AGS4 / Astal (GTK4)** Omni-Bar (`configs/astal/`) und Terminal-CLI (`balo`, `balo-engine`, `balonixos-orchestrator`)
- **Persistence:** `state/` (Laufzeit, `sqlite-vec`, Btrfs Undo) + `system/llm-agent/memory.md`

## Architecture

```
┌──────────────────────────────────────────────────────────────┐
│  Experience (Level 3)                                        │
│  ┌───────────────────┐  ┌─────────────┐  ┌────────────────┐  │
│  │AGS4 / Astal OmniUI│  │ Voice Input │  │  Terminal CLI  │  │
│  └─────────┬─────────┘  └──────┬──────┘  └───────┬────────┘  │
│            └───────────────────┼─────────────────┘           │
│                                ▼                             │
│  ┌─────────────────────────────────────────────┐             │
│  │  Unix socket / IPC: balonix-harness.sock    │             │
│  └─────────────────┬───────────────────────────┘             │
└────────────────────┼─────────────────────────────────────────┘
                     ▼
┌──────────────────────────────────────────────────────────────┐
│  System (Level 2)                                            │
│  ┌─────────────────────────────────────────────┐             │
│  │  LLM runtime (llama-server, ProtectHome)    │             │
│  │  gemma-4-e2b (:8089) + embeddinggemma-2     │             │
│  └─────────────────┬───────────────────────────┘             │
│                    ▼                                         │
│  ┌─────────────────────────────────────────────┐             │
│  │  Balo — Rust Orchestrator (validator + Gate)│             │
│  │  1. Completeness & intent cascade (ADR-0015)│             │
│  │  2. SafetyCage & 11-skill allowlist         │             │
│  │  3. Generate state/ or settings/modules/nix │             │
│  │  4. Validate & apply via Polkit (flock)     │             │
│  └─────────────────┬───────────────────────────┘             │
│                    ▼                                         │
│  ┌─────────────────────────────────────────────┐             │
│  │  Nix module + nixos-rebuild test/switch     │             │
│  └─────────────────────────────────────────────┘             │
└──────────────────────────────────────────────────────────────┘
```

## Intent DSL

Every agent action is an `Intent` — a JSON object with at minimum:

```json
{
  "skill": "InstallApplications",
  "version": "1",
  "params": { "...": "..." }
}
```

The Rust orchestrator has a typed definition for every registered
skill. If the JSON doesn't match, the request is rejected at parse
time — no further processing.

## Registered Skills (`ALLOWED_SKILLS` in `validator.rs`)

Currently `system/llm-agent/orchestrator/src/validator.rs` enforces an explicit 11-skill allowlist (no free-form shell execution):

| Skill | Required `params` | Purpose |
|---|---|---|
| `InstallApplications` | `apps` | Install approved packages from `nixpkgs` / `balonixOS` into declarative modules |
| `UninstallApplications` | `apps` | Remove previously declared applications safely |
| `InstallCapability` | `capability` | Enable modular BalonixOS capability recipe (e.g. streaming, audio-studio) |
| `ConfigureNiriKdl` | `target`, `action`, `kdl_snippet` | Write validated KDL snippets (`niri validate` pre-checked) |
| `ConfigureAudio` | `profile` | Switch PipeWire / spatial audio profile |
| `SetupStreamingWorkstation` | `encoder` | Configure creator/streaming stack (`nvenc` / `vaapi` hardware matched) |
| `SwitchProfile` | `profile` | Activate a system profile |
| `ExplainSystem` | `topic` | Read-only system/log/module explanation |
| `RunScript` | `name` | Run a named pre-approved script from `balonix.contracts.scripts.allowedScripts` |
| `ConfigureNetworkPort` | `port` | Declaratively manage firewall ports in `managed-network.nix` |
| `ModifyDeclarativeConfig` | `file`, `action`, `snippet` | AST-validated declarative Nix config updates in allowed write-fence paths |

> Note: Catalog UI/Settings actions (126 actions across 48 domains) are separately governed by `experience/settings/catalog.py` (ADR-0010, checked by `scripts/check_catalog.py`) and Rust Talents (`layer6_talents/`).

## Validation Pipeline

For every intent request, the orchestrator runs:

1. **Parse** — Serde rejects malformed JSON.
2. **Skill allowlist** — Verifies skill name is in `ALLOWED_SKILLS` (rejects invented skills).
3. **Parameter & path validation** — Rust types & `SafetyCage` validate required params, Zone boundaries (no Level 0/1 writes), and path confinement.
4. **Fuzzy Package Resolution** — Resolves generic names like `obs` to valid Nixpkgs names via `scripts/launcher/nix_package_resolver.py` / nixpkgs search.
5. **Syntax / Nix Check** — Generated KDL (`niri validate`) or Nix expressions (`nix flake check` / `nix-instantiate`) are verified before activation.
6. **Dry run / Polkit Build** — `nixos-rebuild test` runs via `balonix-rebuild` Polkit (`runuser` + `flock`).
7. **User confirm** — Yellow/Red actions present a human-readable diff for confirmation.
8. **Apply & Snapshot** — Pre-change Btrfs/Git undo snapshot (`state/undo`), then `switch` if confirmed.

## Failure Modes

| Failure | Behavior |
|---------|----------|
| LLM produces invalid JSON | Request rejected, user gets: "I didn't understand, please rephrase." |
| LLM invents a skill name | Step 2 rejects. Agent is told: "I can only do: Install, Audio, Streaming, Switch, Explain, RunScript." |
| Package doesn't exist in nixpkgs | Step 5 fails. Agent reports which package. |
| Build error | Step 6 fails. Agent reports Nix error verbatim. |
| User says no | Step 7 aborts. Nothing changes. |
| Switch fails | Previous generation is still bootable. User is told how to roll back. |

## Memory & Context

The agent has a small persistent memory file:

```
system/llm-agent/memory.md
```

It contains:
- Last 20 user requests (anonymized)
- Current hardware summary (GPU, audio devices)
- Recently installed apps
- Last 5 errors and their fixes
- Target NixOS Generation (e.g. `generation-42`)

This is **not** a chat history. It's a structured note the agent
uses to avoid repeating mistakes. The user can read and edit it.

**Memory Validation (State Desync Prevention):**
Before reading `memory.md`, the agent or frontend must verify that the current NixOS generation matches the target generation stored in the memory file. If the system is older (due to an atomic rollback), the agent discards out-of-sync memories to prevent falsely believing a reverted change is still active.

## What the agent will NOT do (v0.1)

To keep the scope honest:

- ❌ No network access for the LLM (fully local).
- ❌ No voice calls (TTS is in, STT is optional).
- ❌ No multi-step planning across reboots.
- ❌ No automatic rollback (user must decide).
- ❌ No editing of any file outside its workspace.

These are *intentional* v0.1 limits. We can lift them later, one
at a time, with review.
