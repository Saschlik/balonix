# 🗂️ Balonix Documentation — Master Index

> *Single entry point for humans and AI agents alike.*

**Stand**: November 2026 · **Architektur**: 4-Level-Architekturmodell (Zwei-Repo-Split)

---

## 🚀 Quick Start (Humans)

```bash
# Generische OS-Basis prüfen (CI / ohne persönliche Daten)
nix flake check ~/balonixOS

# Persönliches System testen & aktivieren (~/balonix-personal)
nix flake update balonix --flake ~/balonix-personal
sudo nixos-rebuild test --flake ~/balonix-personal#desktop

# Pre-push security gate
bash scripts/gate-check.sh

# AGS/Astal UI live reload after editing TS/TSX files
~/balonixOS/scripts/desktop_apps/reload_shell.sh
```

## 🤖 Quick Start (Local Agent / Balo)

```
1. Read docs/architecture/BALONIX_BALO_ARCHITECTURE.md ← Balo + 3 Takte + Intent-Leiter
2. Read docs/architecture/levels.md                     ← 4-level model & boundaries
3. Write state/* (Takt 1/2) & ~/balonix-personal/settings/modules/*.nix (Takt 3)
4. Run validated tools from ~/balonix-personal/settings/agent-tools/registry.json
5. Local OS daemon logs go to ~/balonix-personal/settings/agent-logs.md
   (IDE agents log to ~/Projects/balonix-agent-logs.md)
```

---

## 📚 Key Documents

| Doc | Purpose | For |
|-----|---------|-----|
| [`README.md`](../README.md) | Onboarding & System-Showcase | New users & developers |
| [`docs/architecture/BALONIX_WHITEPAPER_2026.md`](architecture/BALONIX_WHITEPAPER_2026.md) | Master-Whitepaper & Execution Masterplan | Anyone — read first |
| [`docs/architecture/ZERO_TEXT_TAX_ARCHITECTURE.md`](architecture/ZERO_TEXT_TAX_ARCHITECTURE.md) | **Zero-Text-Tax & Vektor-First Manifest (Stufen A–E):** 1× Vektor + diskrete Rust-Ketten | Anyone (Zukunftsplan) |
| [`docs/engineering-rules.md`](engineering-rules.md) | R-01..R-12 Quality Ratchet & DoD Rules | Developers + Agents |
| [`docs/benchmarks/intent-accuracy.md`](benchmarks/intent-accuracy.md) | Live Intent Scoreboard (ADR-0015, auto-generated) | Agents + QA |
| [`docs/guidelines/`](guidelines/README.md) | Operative Entwickler- & Agenten-Richtlinien (UI/UX, NixOS, Code, Audio) | Developers + Agents |
| [`docs/scripts-catalog.md`](scripts-catalog.md) | Every script categorized with caller & security rules | Humans + Agents |
| [`docs/adr/`](adr/) | Architecture Decision Records (ADR 0001–0023, verbindliche Lesart) | Maintainers |
| [`docs/architecture/`](architecture/) | Architectural specifications (4-level model, security model, whitepapers) | Developers + Agents |
| [`docs/architecture/HYBRID_HARNESS_BLUEPRINT.md`](architecture/HYBRID_HARNESS_BLUEPRINT.md) | 8-Layer Hybrid Agent Harness Architecture & OS Talents | Developers + Agents |
| [`docs/architecture/BALONIX_BALO_ARCHITECTURE.md`](architecture/BALONIX_BALO_ARCHITECTURE.md) | NixOS als Herz, Balo als Nervensystem — drei Takte, ein Zustand, Intent-Leiter, Transaktionsvertrag | Anyone (Konzept) |
| [`docs/architecture/SECURITY_AND_TESTING_REPORT_2026.md`](architecture/SECURITY_AND_TESTING_REPORT_2026.md) | Sicherheits- & Test-Architektur-Bericht (Nov 2026, Invarianten & Kernel-Primitives) | Maintainers + Security |
| [`docs/architecture/niri-grid-whitepaper.md`](architecture/niri-grid-whitepaper.md) | **Das Niri-Raster:** Geometrie-Gesetzbuch (G1–G12) für Struts, Gaps, Zonen & Soft Fullscreen | Designers / Agents |
| [`docs/experience/settings-app-v2.md`](experience/settings-app-v2.md) | Settings 2.0 (GTK4 / Libadwaita, Designsystem, Katalog, 9+ Routen) | UI / Designers / Maintainers |
| [`docs/experience/settings-apply.md`](experience/settings-apply.md) | Drei Takte (live/session/generation), Polkit-Regel `balonix-rebuild` & `balonix-rollback` | Maintainers / Security |
| [`docs/roadmap/`](roadmap/README.md) | Aktuelle Roadmap, Meilensteine & Backlog | Maintainers + Agents |
| [`docs/INDEX.md`](INDEX.md) | This file | Everyone |

---

## 🏗️ Repository Map (4-Level Architecture & Zwei-Repo-Split)

```
balonixOS/                      ← Generische OS-Distribution (Public)
├── README.md                   ← Public showcase & onboarding
├── AGENTS.md                   ← AI Agent working agreement
├── flake.nix                   ← Flake entrypoint & system outputs (lib, nixosModules, pkgs, iso)
├── config-templates/           ← Standard-Vorlagen (*.example) für neue Nutzer
│
├── level0-secrets/             ← 🔒 LEVEL 0 Platzhalter (echte .age Secrets in ~/balonix-personal)
│
├── platform/                   ← 🛡️ LEVEL 1: Immutable Platform Foundation
│   ├── boot/                   ← Lanzaboote Secure Boot UKI, systemd-boot, Plymouth
│   ├── contracts/              ← Immutable whitelist contracts (pre-approved scripts)
│   ├── disko/                  ← Btrfs subvolumes, ZRAM-first hibernation
│   ├── storage/                ← LUKS2 + TPM2 (systemd-pcrlock), hibernation
│   └── hardware/               ← Firmware & CPU microcode
│
├── system/                     ← ⚙️ LEVEL 2: System Services, Audio, Daemons
│   ├── audio/                  ← PipeWire, Spatial HRTF, Realtime quantum
│   ├── core/                   ← Base packages, fonts, CLI, options
│   ├── hardware/               ← Tablet & hardware helpers
│   ├── llm-agent/              ← Balo Rust orchestrator (balonixos-orchestrator + balo-immune v0 (experimental)), balo_engine, runtime
│   ├── network/                ← NetworkManager, VPN
│   ├── niri/                   ← Compositor integration & desktop tools
│   ├── nvidia/                 ← GPU driver & prime setup
│   ├── performance/            ← CPU governor & gamemode
│   ├── security/               ← balo-immune v0 (experimental), Polkit rebuild/rollback, bwrap sandbox, lockscreen
│   └── services/               ← DroidCam, Bluez, Greetd, Indexer, Printing
│
├── profiles/                   ← ⚙️ LEVEL 2: Reusable System Profiles
│   └── base.nix, desktop.nix, creator.nix, developer.nix, gaming.nix
│
├── hosts/example/              ← ⚙️ LEVEL 2: Generischer CI/Beispiel-Host (echte Hosts in ~/balonix-personal)
│
├── experience/                 ← 🎨 LEVEL 3: User Interface & Desktop Apps
│   └── settings/               ← Native GTK4 / Libadwaita Settings 2.0
│
├── configs/                    ← 🎨 LEVEL 3: User-Space Dotfiles & Theming
│   ├── astal/                  ← AGS4 / Astal GTK4 pillbar, launcher, radial menu, notifications
│   ├── niri/                   ← Window manager config (config.kdl)
│   ├── matugen/                ← Material You dynamic theming
│   ├── ghostty/, yazi/, btop/  ← User application configs
│   └── ...
│
├── settings/                   ← 🎨 LEVEL 3 Platzhalter (persönliche Konfig in ~/balonix-personal/settings/)
│
├── scripts/                    ← 🔧 Automation, Tools & CI Gates
│   ├── gate-check.sh           ← Pre-push security & boundary gate
│   ├── quality/                ← DoD & Quality Ratchet (dod.sh, ratchet.py)
│   ├── bench/                  ← Intent-Scoreboard (make_corpus.py, scoreboard.py)
│   ├── desktop_apps/           ← Settings backend, sudo & dialogs
│   └── ...                     ← See docs/scripts-catalog.md
│
├── assets/                     ← 🖼️ Visual Assets (Logos, Fonts, Wallpapers, Screenshots)
└── docs/                       ← 📖 Documentation, ADRs & Architecture Specs
```

---

## 🛡️ 4-Level Boundary Model (Quick Reference)

| Level | Path | Read (Agent) | Write (Agent) | Berechtigung |
|---|---|:---:|:---:|---|
| **L0** | `~/balonix-personal/level0-secrets/` | ❌ | ❌ | Nur mit explizitem Benutzerauftrag via Agenix |
| **L1** | `platform/` | ✅ | ❌ | Keine Änderungen ohne ausdrückliche Erlaubnis |
| **L2** | `system/`, `profiles/`, `hosts/` | ✅ | ✅ | System-Module & Orchestrator (Validierung vor Commit) |
| **L3** | `experience/`, `configs/`, `~/balonix-personal/settings/` | ✅ | ✅ | UI, Theming, User-Einstellungen (Kein `sudo` nötig) |

---

## 🔧 Where to Start (by task)

| I want to… | Go to |
|---|---|
| Understand BalonixOS | [`docs/architecture/BALONIX_WHITEPAPER_2026.md`](architecture/BALONIX_WHITEPAPER_2026.md) |
| Read Architectural Specs | [`docs/architecture/`](architecture/) |
| Add or modify scripts | [`docs/scripts-catalog.md`](scripts-catalog.md) |
| Review standard keybind templates | [`config-templates/keybinds.kdl.example`](../config-templates/keybinds.kdl.example) *(persönlich: `~/balonix-personal/settings/keybinds.kdl`)* |
| Configure a graphics tablet | [`docs/development/graphics-tablet.md`](development/graphics-tablet.md) |
| Firmware-Updates (fwupd / UEFI / TPM2-Rebind) | [`docs/development/firmware.md`](development/firmware.md) |
| Edit theme / colors | [`configs/matugen/`](../configs/matugen/) |
| Run security & lint gate | `bash scripts/gate-check.sh` |
| Log IDE agent work | `~/Projects/balonix-agent-logs.md` |

---

Stand: November 2026 · BalonixOS 4-Level-Architektur