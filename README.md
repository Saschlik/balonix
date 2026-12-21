<p align="center">
  <img src="./assets/logo/logo_balonix_d_soft_dark.png" alt="BalonixOS Logo" width="160" />
</p>

<h1 align="center">BalonixOS</h1>

<p align="center">
  <strong>A beginner-friendly, sovereign NixOS desktop with Niri, AGS/Astal (GTK4), and a local Rust assistant.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Status-Early%20Alpha%20(Untested%20ISO)-orange" alt="Status: Early Alpha" />
  <a href="https://nixos.org"><img src="https://img.shields.io/badge/NixOS-26.11%20Unstable-5277C3?logo=nixos&logoColor=white" alt="NixOS" /></a>
  <a href="https://github.com/YaLTeR/niri"><img src="https://img.shields.io/badge/Compositor-Niri%20Scrollable%20Tiling-2AA198" alt="Niri" /></a>
  <a href="https://github.com/Aylur/ags"><img src="https://img.shields.io/badge/Shell-AGS%2FAstal%20%2B%20Libadwaita-E5A50A" alt="Shell" /></a>
  <img src="https://img.shields.io/badge/Design-No--Border%20%2B%20Material%203-9B59B6" alt="Design" />
  <img src="https://img.shields.io/badge/Security-TPM2%20%2B%20LUKS2%20%2B%20Agenix-2ECC71" alt="Security" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL%20v3-blue.svg" alt="License" /></a>
</p>

> **Early Public Alpha — Please Read First**
>
> BalonixOS is actively used as the creator's daily driver, **but this first public release is still largely untested on external hardware.** A full end-to-end fresh installation from the ISO (`ISO → balonix-install → first boot → onboarding`) on third-party machines has **not** yet been completed. Expect rough edges, try it in a VM first, and **always back up your data** before installing on real hardware. Bug reports and feedback are warmly welcome!

---

<p align="center">
  <img src="./assets/gifs/niri_ribbon_flow.gif" alt="BalonixOS Niri Desktop Preview" width="100%" />
</p>

---

## Why BalonixOS? (Skip the NixOS Day-1 Ritual)

Installing vanilla NixOS usually means spending hours copying boilerplate for flakes, unfree packages, binary caches, disk cleanup, Flatpak, fonts, audio, and a working Wayland desktop. **BalonixOS gives you all of those best practices out of the box** — while keeping your personal config cleanly separated from the OS:

- **Ready-to-use NixOS defaults:** Flakes, `nix-command`, `allowUnfree`, `nix-ld` (for standard Linux binaries), `auto-optimise-store`, weekly garbage collection, binary caches, and Flatpak/Flathub are preconfigured.
- **OS vs. Personal separation:** BalonixOS ships as a generic system flake; your own host, apps, keybinds, and encrypted secrets live in a separate `balonix-personal` folder generated for you by the installer.
- **Guided installer & onboarding:** `balonix-install` walks you through disk setup, LUKS2 encryption, and optional TPM2 unlock with interactive menus. On first login, a 5-step graphical onboarding lets you pick your browser, apps, and gaming tools.
- **Safe updates & instant rollbacks:** Every update creates a new bootable generation. If anything breaks, pick the previous generation in the boot menu — or roll back with one command.
- **EU-First & Open-Source-Strict:** Core components and assets use recognized open-source or public-domain licenses (`GPL-3.0`, `MPL-2.0`, `MIT`, `LGPL`, `CC0`).
- **Local-First & Zero Idle VRAM:** Disk encryption uses LUKS2 + TPM2 (`systemd-pcrlock`), secrets use `agenix`, and optional local AI models (`embeddinggemma-2` / `gemma-4-e2b` via `llama-server`) run strictly on demand and unload to 0 MB VRAM when idle.
- **Borderless Material 3 UI (`border.width: 0`):** Clean, outline-free surfaces colored dynamically by Matugen from your active wallpaper.

---

## Day-1 Cheat Sheet (No Nix Jargon Required)

Once installed, these are the only commands most users ever need:

| What you want to do | How |
| :--- | :--- |
| **Install an app** | Use the graphical **Onboarding / Settings**, install via **Flatpak** (Flathub is ready out of the box), or add the package name to `~/balonix-personal/settings/modules/06-apps/02-packages.nix` and run `balonix-update`. |
| **Update the system** | Run `balonix-update` (updates safely and builds a new generation). |
| **Undo a bad update** | Run `sudo nixos-rebuild --rollback` — or simply select the previous entry in the boot menu after restarting. |
| **Free disk space** | Run `balonix-update --gc` (old unused generations are also cleaned up automatically on a schedule). |
| **Change keybinds / monitors** | Edit the files inside `~/balonix-personal/settings/` (`keybinds.kdl`, `monitors.kdl`, `input.kdl`) — OS updates will never overwrite them. |

---

## Project Status

| Component | Status | Notes |
| :--- | :--- | :--- |
| **NixOS Flake & Profiles** | Early Alpha (Daily Driver) | Modular `platform/` + `system/` + `profiles/` flake; evaluated on author's desktop. |
| **Installer ISO & `balonix-install`** | **Untested on external hardware** | Builds a minimal live ISO; full clean-install KVM/bare-metal QA pending. |
| **Niri Compositor & AGS4/Astal Shell** | Alpha (Daily Driver) | Dynamic Island / Top-Bar pills, media, notifications, launcher, Matugen theming. |
| **Settings 2.0 (GTK4/Libadwaita) & PipeWire** | Alpha | Display, PipeWire quantum, 7.1 HRTF binaural audio (SpatialWire / KEMAR), NixOS options. |
| **`balo` Rust Orchestrator (`balonixos-orchestrator`)** | Alpha | 4-stage routing (`reflex` → `match` → `planner` → `llm`), post-LLM safety gate, catalog validation. |

---

## Desktop Experience

### 1. Niri Scrollable Window Ribbon

Windows arrange on an infinite horizontal ribbon instead of shrinking into tiny tiles. Column widths and focus navigation (`Mod + H / L`) stay predictable across workspaces.

<p align="center">
  <img src="./assets/gifs/niri_ribbon_flow.gif" alt="Niri Infinite Ribbon Flow" width="90%" />
</p>

### 2. AGS/Astal Dynamic Island & Top-Bar

A unified GTK4 shell bar with modular pills (clock/workspaces, active media/notifications, system controls, and timer pill) styled with Matugen Material 3 colors.

<p align="center">
  <img src="./assets/gifs/dynamic_island_morph.gif" alt="AGS/Astal Morphing Dynamic Island" width="100%" />
</p>

### 3. Native Settings & SpatialWire 7.1 Binaural Audio

A native GTK4 / Libadwaita control center covering monitors, Niri layout rules, PipeWire buffer quantum (128 to 1024 samples), and **SpatialWire** — PipeWire-native 7.1 binaural HRTF surround filtering using open KEMAR impulse responses *(no headtracking, single-quantum low latency)*.

<p align="center">
  <img src="./assets/gifs/spatial_3d_audio.gif" alt="BalonixOS Settings & SpatialWire Audio" width="90%" />
</p>

### 4. Local Orchestrator (`balo`)

Natural-language commands entered in the Omni-Bar (`Mod + Space`) are routed deterministically first and only invoke local models when needed.

<p align="center">
  <img src="./assets/gifs/balo_ai_interaction.gif" alt="Balo Live Interaction" width="90%" />
</p>

<p align="center">
  <img src="./assets/gifs/local_ai_orchestrator.gif" alt="Balo Terminal Orchestrator" width="90%" />
</p>

<details>
<summary><strong>Screenshots (Full Resolution)</strong></summary>
<br>

- **Clean Desktop:**
  ![BalonixOS Clean Desktop](./assets/screenshots/balonix_clean_desktop.png)
- **Settings — Audio & SpatialWire:**
  ![BalonixOS Audio & SpatialWire](./assets/screenshots/balonix_settings_audio.png)
- **Multi-App Niri Workflow:**
  ![BalonixOS Desktop Showcase](./assets/screenshots/balonix_desktop_showcase.png)

</details>

---

## Architecture

BalonixOS isolates responsibilities across four levels so user-space UI and AI tooling cannot silently mutate boot or secret state:

```text
Level 3: Experience   -> Niri KDL, AGS4/Astal (GTK4), Libadwaita Settings, Ghostty
Level 2: System       -> NixOS modules, PipeWire, Daemons, Rust Orchestrator (balo)
Level 1: Platform     -> Linux 6.18 / Zen kernel, Disko Btrfs, LUKS2, TPM2, Lanzaboote UKI
Level 0: Secrets      -> Agenix encrypted .age files (decrypted to RAM only)
```

### How `balo` Separates Control Plane from Data Plane

Instead of letting an LLM execute arbitrary shell commands, the Rust harness (`balonixos-orchestrator`) owns control flow, permissions, and execution:

```text
User Input (Mod + Space)
   │
   ▼
0. Prompt-Injection & Mode Gate (SafetyCage)
   │
   ▼
1. Deterministic Reflex & Catalog Match (< 0.2 ms, 0 MB VRAM)
   │  └─ fallback if ambiguous ─▶ 2. embeddinggemma-2 semantic match (~14 ms)
   │  └─ fallback if multi-step ─▶ 3. ConceptPlanner DAG
   │  └─ last resort ─▶ 4. gemma-4-e2b on-demand (proposes [ACTION:...] tags only)
   ▼
Post-LLM Safety Gate (gate_post_llm_tool_call) + Write-Fence Check
   │
   ▼
Sequential Execution + Undo Journal (Btrfs CoW / NixOS Generation)
```

- **The LLM proposes; Rust decides and executes.** Every `[ACTION:...]` tag passes through `SafetyCage` before touching files or system state.
- **Three latency tiers (`Takte`):** Live tweaks (`<= 50 ms`), Session reloads (`0.2–2 s`), and Declarative Generations (`20–120 s`, `nix build` + `nixos-rebuild test`).
- **Write-Fence isolation:** Runtime state and generated KDL live in `state/`; declarative system mutations go exclusively through typed Nix fragments (`settings/modules/**/*.nix`).
- **Secure Boot & LUKS2:** Secure Boot (`boot.lanzaboote`) defaults to `false` until you enroll your own keys via `sudo balonix-setup-secureboot`, so fresh installs boot safely on any UEFI system. Your LUKS passphrase always stays active as a fallback alongside TPM2 auto-unlock.

---

## Default Keybindings

Keybindings live in [`config-templates/keybinds.kdl.example`](./config-templates/keybinds.kdl.example) (`Mod` = Super / Windows key):

| Shortcut | Action |
| :--- | :--- |
| `Mod + Space` | Open Balo Omni-Bar / Launcher (AGS4) |
| `Mod + Return` | Open Ghostty terminal |
| `Mod + W` | Launch web browser |
| `Mod + Q` | Close focused window |
| `Mod + H` / `Mod + L` (or Arrow keys) | Move focus left / right along the Niri ribbon |
| `Mod + R` | Cycle preset column width |
| `Mod + Shift + R` | Cycle preset window height |
| `Mod + Shift + V` | Toggle floating / tiling |
| `Mod + Shift + D` | Toggle light / dark theme (`theme_ctl.sh`) |
| `Mod + Shift + E` | Exit Niri session |
| `Mod + Shift + /` | Show Niri hotkey overlay |

---

## Getting Started (Evaluation & Installation)

> Remember: this release is **Early Alpha / untested on external hardware**. Testing in a VM first is strongly recommended.

### Option 1: Build & Boot the Minimal Installer ISO

```bash
git clone -b alpha https://github.com/Saschlik/balonix.git
cd balonix
nix build .#iso
# Output: result/iso/balonixos-26.12-x86_64.iso
```

Boot the live ISO and launch the guided installer (internet connection required to download flake inputs):

```bash
sudo balonix-install
```

The installer walks you through disk selection, GPT/EFI + LUKS2 encryption, Btrfs subvolumes (`@`, `@home`, `@nix`, `@log`), hardware/GPU detection, and optional TPM2 auto-unlock.

### Option 2: Check the Flake Without Installing

```bash
nix flake check
bash scripts/gate-check.sh --quick
```

### Option 3: Use as a NixOS Flake Input

In your own NixOS `flake.nix` (keep your hardware configuration and `agenix` secrets strictly in your own private host repo):

```nix
{
  inputs.balonix.url = "github:Saschlik/balonix/alpha";

  # Inside your nixosSystem modules:
  # inputs.balonix.nixosModules.default
  # inputs.balonix.nixosModules.desktop
}
```

---

## Tech Stack

- **Base OS:** NixOS 26.11 (`nixos-unstable`)
- **Architectures:** `x86_64-linux` (primary), `aarch64-linux`
- **Compute Backends:** Auto-detected NVIDIA (CUDA), AMD Radeon (Vulkan/Mesa), Intel Arc/iGPU (Vulkan), or CPU fallback
- **Wayland Compositor:** Niri (Rust / Smithay)
- **Audio:** PipeWire + WirePlumber + 7.1 binaural HRTF filter (SpatialWire / open KEMAR impulse responses)
- **Shell & Apps:** AGS4 / Astal (GTK4 / TypeScript), GTK4 + Libadwaita Settings, Ghostty + Fish
- **Theming:** Matugen dynamic Material 3 generator

---

## Repository Structure

```text
balonixOS/
├── assets/                 # Logos, fonts, wallpapers, screenshots, preview GIFs
├── config-templates/       # Default *.example templates for new installations
├── configs/                # Shell & app configs (AGS4/Astal, Niri KDL, Ghostty, Matugen)
├── docs/                   # Architecture specs, ADRs, benchmarks, guidelines
├── experience/             # Level 3 GTK4/Libadwaita apps (Settings 2.0, Clock, Onboarding)
├── hosts/example/          # Generic CI / reference host configuration
├── level0-secrets/         # Placeholder directory (real .age secrets live in host repo)
├── pkgs/                   # Custom Nix derivations (balonix-shell, clickclick)
├── platform/               # Level 1: Boot (Lanzaboote UKI), LUKS2/TPM2, Installer ISO
├── profiles/               # Reusable NixOS role profiles (base, desktop)
├── scripts/                # Backend daemons, gate checks, benchmarks, helpers
├── settings/               # Placeholder directory (user host overrides live externally)
├── talents.d/              # Declarative local talent recipe definitions
└── system/                 # Level 2: NixOS modules, PipeWire, Niri integration, Rust orchestrator
```

---

## Contributing & Security

- **Contributing:** See [`CONTRIBUTING.md`](./CONTRIBUTING.md) for architecture boundaries, borderless UI rules, and local checks.
- **Security Policy:** See [`SECURITY.md`](./SECURITY.md) for trust boundaries and private vulnerability reporting.
- **Fork notice:** If you fork BalonixOS, update the repository URLs in `system/core/branding.nix`, `platform/installer/scripts/balonix-install`, `system/core/balonix-cli.nix`, and `flake.nix` to point to your own fork.

---

## Author

- **Creator & Lead Architect:** Aleksander Sebalo ([@Saschlik](https://github.com/Saschlik))

---

## License

BalonixOS is licensed under the **GNU General Public License v3.0 (GPL-3.0)** — see [`LICENSE`](./LICENSE).  
Audio impulse responses, fonts, and visual assets adhere to FOSS and Public-Domain (`CC0` / `MIT` / `OFL`) licensing guidelines documented in [`docs/legal/LICENSES_AND_COMPLIANCE.md`](./docs/legal/LICENSES_AND_COMPLIANCE.md).
