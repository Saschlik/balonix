# ⚙️ `system/` — Core Declarative NixOS Modules (Level 2)

> **Zweck:** Enthält die modularen, deklarativen **NixOS-Systembausteine** und Daemons von BalonixOS.
> **Level:** Level 2 (System & Immune Core — erfordert Validierung vor Commit).

---

## 🏛️ Modul-Übersicht & Zuständigkeiten

| Unterordner | Zuständigkeit | Wichtigste Dateien |
|---|---|---|
| [`core/`](core/) | Basissystem, Schriftarten, System-Optionen, Distribution-CLI | `options.nix`, `packages.nix`, `fonts.nix`, `balonix-cli.nix` |
| [`hardware/`](hardware/) | Grafiktabletts (`wacom`, `uclogic`, OpenTabletDriver) | `tablet.nix` |
| [`services/`](services/) | Systemd-Dienste, Display Manager, Launcher, Drucker/Bluetooth | `default.nix`, `greetd.nix`, `launcher.nix`, `balo-indexer.nix`, `printing.nix` |
| [`audio/`](audio/) | PipeWire Bit-Perfect Audio-Engine, WirePlumber, Low-Latency, 7.1 HRTF | `default.nix` |
| [`network/`](network/) | NetworkManager, VPN-Integration, Firewall-Regeln | `default.nix`, `vpn.nix` |
| [`niri/`](niri/) | Niri Compositor-Paket, Desktop-Tools, Home-Manager-Links | `default.nix`, `desktop-tools.nix`, `home-manager.nix` |
| [`nvidia/`](nvidia/) | Proprietärer NVIDIA-Treiber, Power-Management, Kernel-Module | `default.nix` |
| [`performance/`](performance/) | ZRAM-Swap, Swappiness, CPU-Governor, Ananicy-cpp-Scheduler | `default.nix` |
| [`security/`](security/) | Polkit-Rebuild/Rollback, Sandbox, Lockscreen | `default.nix`, `rebuild.nix`, `sandbox.nix`, `lockscreen.nix` |
| [`llm-agent/`](llm-agent/) | Balo Rust-Orchestrator (`balonixos-orchestrator`), Balo-Engine, `llama-server` Runtime, Recipes | `orchestrator/`, `balo_engine/`, `runtime.nix`, `recipes/` |

---

## 🧭 Leitfaden für AI-Agenten
* **Pakete hinzufügen:**
  * Persönliche App nur für den eigenen Host → **`~/balonix-personal/settings/modules/06-apps/02-packages.nix`** (`balonix.personal.packages`).
  * Allgemeines Kernpaket der gesamten Distribution → `system/core/packages.nix` (Level 2).
* **Validierung:** Vor jedem Commit oder Rebuild nach Änderungen in `system/` muss zwingend `bash scripts/gate-check.sh` und `nix flake check ~/balonixOS` ausgeführt werden.
