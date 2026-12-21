# BalonixOS — The Four Levels (4-Ring-Vertrauensmodell v2.0)

> **Architektur-Update (ADR-0018):** Aktualisiert auf das **4-Ring-Vertrauensmodell v2.0** (Blast-Radius × 3 Takte nach ADR-0012 × Zwei-Repo-Split nach ADR-0005). Aktueller UI-Stack: **AGS4 / Astal (GTK4)** (`configs/astal/`) + **GTK4/Libadwaita** (`experience/settings/`).

> *Why we split the system this way, and how each boundary is technically enforced.*

## The Idea

BalonixOS is one NixOS system, structured into **four strict Trust & Blast-Radius Rings (Levels 0–3)**.

In NixOS, modules evaluate into a single flat system graph (unlike OSI network layers, Nix modules can import contracts across boundaries). Therefore, the purpose of the four levels is **not** a rigid "never skip a layer" rule, but **strict containment of blast radius and write access**:
- **Trust & Blast-Radius (Levels/Rings 0–3):** Secrets, boot foundation, generic OS capabilities, and user space/runtime are isolated by kernel, compiler, and orchestrator gates.
- **Latency (3 Takte, ADR-0012):** `live` (IPC ≤ 50 ms), `session` (`state/generated/*.kdl`), `generation` (`settings/modules/**/*.nix` → `nixos-rebuild`).
- **Ownership (Two-Repo-Split, ADR-0005):** Universal OS (`~/balonixOS`) vs. personal machine & encrypted secrets (`~/balonix-personal`).

Why? Because the moment a UI app or a local AI agent (`Balo`) can mutate files inside your home directory, standard Linux UID separation alone is no longer enough to protect your credentials, boot chain, and reproducible OS core. The four rings turn prose guidelines into enforceable boundaries.

---

## Level 0 — Secrets & Identity 🔒

**Plain meaning:** the safe where passwords, keys, and tokens live.

**What lives here:**
- TPM2 PIN / recovery key
- SSH private keys
- VPN credentials (e.g. NordVPN)
- API tokens (OBS, GitHub, etc.)
- `.env` files for any service
- GPG keys

**Technical reality:** files are stored **encrypted at rest** using
`agenix` (age + SSH keys) inside the private host repository
(`~/balonix-personal/level0-secrets/agenix/*.age`; `~/balonixOS/level0-secrets/`
is only an empty placeholder). They are only decrypted at
boot and live in volatile memory at `/run/agenix/`.
The Nix store never contains plaintext secrets.

**Forbidden:**
- ❌ Plaintext secrets in any `.nix` file.
- ❌ Plaintext secrets in `git`.
- ❌ The Local Agent (Level 3) reading secrets directly. It only ever
  receives a *path* to a secret (`/run/secrets/obs-token`), never the
  value itself.

**Invariants:**
1. `git grep` on the repo must never find a real password or token.
2. A fresh `nixos-rebuild` on a clean checkout must work without
   prompting for secrets that aren't strictly needed at build time.

---

## Level 1 — Platform / Foundation 🏗️

**Plain meaning:** the foundation of the house. If this is broken, the
computer doesn't boot.

**What lives here:**
- Disk layout (`disko` configurations) + ZRAM-first hibernation (ADR-0016)
- LUKS2 encryption + `systemd-pcrlock` dynamic TPM2 auto-unlock policy
- Signed Unified Kernel Images (Lanzaboote Secure Boot UKI) & `systemd-boot`
- Lock-before-Sleep (`balonix-lock-listener`) & `balonix-enroll-tpm2`
- Kernel selection (`linux-zen`, tunables)
- Initrd modules & btrfs subvolumes (`@`, `@home`, `@nix`, `@log`)

**Sub-structure:**
```
platform/
├── storage/            # luks-tpm2.nix, luks-tpm2.md, hibernation.nix
├── disko/              # Btrfs/LUKS disk layouts
├── boot/               # systemd-boot.nix, secure-boot.nix (Lanzaboote UKI), plymouth
├── kernel/             # stable kernel selection & tunables
├── installer/          # the BalonixOS ISO + balonix-install script
└── contracts/          # NixOS option definitions exposed to Level 2
```

**Forbidden:**
- ❌ Level 3 / UX code making assumptions about the partition layout.
- ❌ Secrets in cleartext (those are Level 0).

**Invariants:**
1. Every BalonixOS install must have full-disk encryption.
2. Every BalonixOS install must have TPM2 enrolled.
3. Booting must work even if no Level 2/3 modules are present.

---

## Level 2 — System / Capabilities ⚙️

**Plain meaning:** the *stuff that runs* on top of the foundation.
The "furniture" of the house.

**What lives here:**
- Window manager (Niri) configuration
- Audio (PipeWire) setup
- Network manager + firewall rules
- System services (Bluetooth, printing, watchdog, drive monitor, indexer)
- Security & immune core (`balo-immune v0 (experimental)` `fanotify` + Landlock LSM, Polkit rebuild/rollback, `bwrap` sandbox)
- Local LLM runtime (`llama-server` on-demand with `ProtectHome=tmpfs`: `gemma-4-e2b` :8089, `embeddinggemma-2` :8090)
- The Balo Rust orchestrator (`balonixos-orchestrator`) that executes validated intents & OS talents

**Sub-structure:**
```
system/
├── niri/               # WM module & desktop-tools
├── audio/              # PipeWire + 7.1 HRTF module
├── core/               # Base packages, fonts, CLI, options
├── hardware/           # Graphics tablet & input rules
├── network/            # NetworkManager + VPN + firewall
├── nvidia/             # GPU drivers & CUDA tuning
├── performance/        # Scheduler, gamemode & power profiles
├── security/           # balo-immune v0 (experimental), rebuild.nix, sandbox.nix, lockscreen.nix
├── services/           # systemd user/system services & balo-indexer
└── llm-agent/          # llama-server runtime + Rust orchestrator + balo_engine
    ├── runtime.nix
    ├── balo_engine/
    └── orchestrator/   # Rust crate (Balo Orchestrator + balo-immune v0 (experimental))
```
*(Per-machine hardware hosts like `hosts/desktop/` live in `~/balonix-personal/hosts/`; `~/balonixOS/hosts/example/` is the generic CI target.)*

**Forbidden:**
- ❌ Level 3 reaching in to edit systemd units directly. It must go
  through the orchestrator.
- ❌ Hardcoded secrets (always reference Level 0 paths).

**Invariants:**
1. Every "capability" is a NixOS module that can be turned on/off
   with a single boolean — no shell scripts in cron doing the work.
2. Every capability is documented in this directory's README.

---

## Level 3 — Experience / Interaction 🎨

**Plain meaning:** the paint, the lights, the remote control. The part
the user (and the agent) actually touch.

**What lives here:**
- AGS4 / Astal GTK4 shell (`configs/astal/`: bar pills, Dynamic Island / Omni-Bar, radial menu, notifications, app drawer)
- Balonix Settings 2.0 (`experience/settings/`: Python + GTK4 + Libadwaita)
- Niri KDL window rules, animations & Matugen dynamic theming (`configs/`)
- Machine-local personal settings (`~/balonix-personal/settings/`: `keybinds.kdl`, `monitors.kdl`, `input.kdl`, `modules/**/*.nix`)

**Sub-structure:**
```
experience/
└── settings/           # Native GTK4 / Libadwaita Settings 2.0 (126 catalog actions)

configs/
├── astal/              # AGS4 / Astal GTK4 TypeScript widgets & CSS
├── niri/               # Niri KDL composition & source/*.kdl rules
└── matugen/            # Material 3 template engine
```

**Forbidden:**
- ❌ **No `sudo`.** Level 3 may not run privileged commands directly.
- ❌ No editing of Level 1 files (boot, disk, kernel).
- ❌ No reading of Level 0 secrets — only references via path.
- ❌ No imperative system changes ("restart this service") — it must
  produce a declarative intent and hand it to the Level 2 orchestrator.

**Invariants:**
1. Killing the entire `experience/` tree must leave the system
   functional. (Try it: rename it, rebuild. You should still have
   a working TTY.)
2. The Local Agent cannot perform an action that isn't in the
   registered skill list (see [`agent-spec.md`](./agent-spec.md)).

---

## Profiles & Personal Host Separation 🧩 (Two-Repo Split)

To make BalonixOS a **universal NixOS derivative** while cleanly separating personal machine setups from OS core development:

- **`~/balonixOS` (`profiles/` & `hosts/example/`)**: Modular, reusable profiles (`base.nix`, `desktop.nix`, `developer.nix`, `creator.nix`, `gaming.nix`) and generic CI template without personal machine state.
- **`~/balonix-personal` (`hosts/desktop/` & `settings/modules/`)**: Personal host instance (`hosts/desktop/default.nix`, `settings/{keybinds,monitors,input}.kdl`, declarative Takt-3 `settings/modules/**/*.nix` per ADR-0013) linked to encrypted Level 0 secrets (`~/balonix-personal/level0-secrets/agenix/`).
- **Deterministic Builds:** All personal overrides are version-controlled Nix modules consumed alongside `inputs.balonix.url = "git+file:///home/<user>/balonixOS?ref=alpha"`.

---

## Interfaces & Enforcement Between Rings

Each boundary is enforced mechanically (see [ADR-0018](../adr/0018-vier-ring-vertrauensmodell-v2.md)), not just by folder conventions:

| Boundary | Contract & Enforcement | Where it lives |
|---|---|---|
| **Ring 3 → Ring 2** | Structured `[ACTION:...]` / Intent → Rust `SafetyCage` allowlist + Polkit `balonix-rebuild` → `state/` (Takt 1–2) or `~/balonix-personal/settings/modules/**/*.nix` (Takt 3) | `system/llm-agent/orchestrator/`, `system/security/rebuild.nix`, `state/` |
| **Ring 2 → Ring 1** | Declarative NixOS options & boot/storage contracts; CI gate forbids UI imports in `platform/` | `platform/` *(Note: `platform/contracts/pre-approved-scripts.nix` is legacy-placed in L1 and scheduled for Ring 2 `system/security/` migration)* |
| **Ring 2 → Ring 0** | Path-only references (`/run/agenix/<name>`), `ProtectHome=tmpfs`, `bwrap`, `fanotify` Vault-Gate | `~/balonix-personal/level0-secrets/agenix/`, `system/llm-agent/runtime.nix`, `system/security/immune.nix` |
| **Ring 1 → Ring 0** | LUKS2 + `systemd-pcrlock` + agenix RAM decryption at boot, zero plaintext on disk | `~/balonix-personal/level0-secrets/agenix/secrets.nix`, `platform/storage/` |

If a component needs to cross a boundary *without* an explicit contract, we add the contract and enforcement gate first, then implement the feature.

---

## Migration Status

| Old location | New location | Status |
|--------------|--------------|--------|
| `settings/secrets/*` (plaintext) | `~/balonix-personal/level0-secrets/agenix/` | ✅ done |
| `system/modules/system/boot.nix` | `platform/boot/` (`systemd-boot.nix`, `secure-boot.nix` UKI) | ✅ done |
| `system/modules/hardware/*` | `platform/storage/`, `platform/kernel/`, `platform/disko/` | ✅ done |
| `system/modules/desktop/*` | `system/niri/`, `system/audio/`, `system/security/`, etc. | ✅ done |
| `configs/quickshell/*` | `configs/astal/` (AGS4 / Astal GTK4) | ✅ done |
| `experience/balonix-settings/` | `experience/settings/` (GTK4 / Libadwaita Settings 2.0) | ✅ done |

See [`../../docs/roadmap/README.md`](../../docs/roadmap/README.md) for current phase status.
