<p align="center">
  <img src="./assets/logo/logo_balonix_d_soft_dark.png" alt="BalonixOS Logo" width="136" />
</p>

<h1 align="center">BalonixOS</h1>

<p align="center">
  <strong>A calm, sovereign NixOS desktop controlled by <em>Balo</em> — local intent routing in milliseconds, on-demand LLM, and always reversible.</strong>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Status-Early%20Alpha%20(Untested%20ISO)-orange" alt="Status: Early Alpha" />
  <a href="https://nixos.org"><img src="https://img.shields.io/badge/NixOS-Unstable-5277C3?logo=nixos&logoColor=white" alt="NixOS Unstable" /></a>
  <a href="https://github.com/YaLTeR/niri"><img src="https://img.shields.io/badge/WM-Niri-2AA198" alt="Niri" /></a>
  <a href="https://github.com/Aylur/ags"><img src="https://img.shields.io/badge/Shell-AGS4%2FAstal-E5A50A" alt="Shell" /></a>
  <img src="https://img.shields.io/badge/AI-Local%20%C2%B7%20On--Demand%20LLM-2ECC71" alt="Local AI" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-blue.svg" alt="License" /></a>
</p>

> **Early Public Alpha:** Daily driver on the creator's PC, but **fresh ISO installation (`ISO → balonix-install → onboarding`) is not yet verified on third-party hardware.** Try it in a VM first and back up your data.

<p align="center">
  <img src="./assets/gifs/niri_ribbon_flow.gif" alt="BalonixOS Niri Desktop Preview" width="100%" />
</p>

---

## Meet Balo — Not a Chatbot. A Reflex.

Most AI tools bolt a slow LLM onto your desktop and make you wait seconds just to dim a monitor — or worse, let a model guess shell commands. **Balo** (`balonixos-orchestrator`, Rust) flips the architecture:

- **1× Vector Pass + Stage-2 Reranker, `0 MiB` Idle VRAM:** Every prompt runs through `embeddinggemma-2` once on CPU (`--device none --n-gpu-layers 0`), backed by the zero-dependency Vector-Head loader (`< 0.25 ms` CPU) and an optional-on-disk Stage-2 CPU reranker (`mmarco-v2-Q8_0`, `VK_ICD_FILENAMES=/dev/null`) — handling typos, mixed language, and multi-action commands without warming up a big LLM. *(Measured: `0 MiB` VRAM; embedding worker `~506 MiB` RSS / `~140 MiB` private freshly loaded, 4 Rust daemons `~16 MiB` RAM, reranker `~270 MB` PSS when model present; `gemma-4-e2b` stays unloaded until needed.)*
- **No Shell Roulette:** *The LLM proposes; Rust decides.* Optional `gemma-4-e2b` wakes up on demand only for genuine questions and unloads when idle. Every `[ACTION:...]` passes `SafetyCage` and a strict Write-Fence before touching the system.
- **Local, Verified & Reversible:** **139** cataloged system actions (48 domains: monitors, audio, scenes, apps, timers, files) with post-action checks, undo history, and NixOS rollback generations. **Zero cloud. Zero telemetry.**

<p align="center">
  <img src="./assets/gifs/balo_ai_interaction.gif" alt="Balo Live Interaction" width="92%" />
</p>

---

## Why BalonixOS?

- **Skip the NixOS Day-1 Ritual:** Flakes, `allowUnfree`, `nix-ld`, binary caches, `auto-optimise-store`, scheduled GC, Flatpak/Flathub, PipeWire, and a full Wayland desktop work out of the box.
- **OS vs. Personal Split:** Updates never overwrite your setup — your apps, keybinds, monitors, and `agenix` secrets live cleanly in your separate `balonix-personal` folder.
- **Calm Material 3 Desktop:** Niri scrollable tiling, AGS4/Astal Dynamic Island, Matugen wallpaper colors, GTK4/Libadwaita Settings, and **SpatialWire** 7.1 binaural HRTF audio *(PipeWire-native, low latency, no headtracking)*.
- **EU-First & Open-Source-Strict:** Core code and assets use open-source or public-domain licenses (`GPL-3.0`, `MPL-2.0`, `MIT`, `LGPL`, `CC0`).

<details>
<summary><strong>More Previews & Screenshots</strong></summary>
<br>

- **Dynamic Island & Top-Bar:**
  ![AGS/Astal Morphing Dynamic Island](./assets/gifs/dynamic_island_morph.gif)
- **Settings & SpatialWire Audio:**
  ![BalonixOS Settings & SpatialWire Audio](./assets/gifs/spatial_3d_audio.gif)
- **Balo Terminal Orchestrator:**
  ![Balo Terminal Orchestrator](./assets/gifs/local_ai_orchestrator.gif)
- **Screenshots:** [Clean Desktop](./assets/screenshots/balonix_clean_desktop.png) · [Audio & SpatialWire](./assets/screenshots/balonix_settings_audio.png) · [Multi-App Workflow](./assets/screenshots/balonix_desktop_showcase.png)

</details>

---

## Day-1 Cheat Sheet

| Goal | Command / Place |
| :--- | :--- |
| **Install an app** | Onboarding / Settings, **Flatpak** (Flathub ready), or add to `~/balonix-personal/settings/modules/06-apps/02-packages.nix` + `balonix-update` |
| **Update** | `balonix-update` |
| **Undo a bad update** | `sudo nixos-rebuild --rollback` (or pick the previous entry in the boot menu) |
| **Free disk space** | `balonix-update --gc` *(also runs automatically)* |
| **Edit keybinds / monitors** | `~/balonix-personal/settings/{keybinds,monitors,input}.kdl` |

---

## Try It (Early Alpha)

```bash
git clone -b alpha https://github.com/Saschlik/balonix.git && cd balonix

# Option A: Build the minimal installer ISO (internet needed during install)
nix build .#iso
# → result/iso/balonixos-26.12-x86_64.iso  (boot & run: sudo balonix-install)

# Option B: Validate without installing
nix flake check && bash scripts/gate-check.sh --quick
```

Using it as a flake input: `inputs.balonix.url = "github:Saschlik/balonix/alpha";`

<details>
<summary><strong>Architecture & Default Keybindings</strong></summary>
<br>

**4-Level Isolation:** `Level 0` Agenix secrets (RAM only) · `Level 1` Platform (LUKS2 + TPM2, Lanzaboote UKI opt-in, Installer ISO) · `Level 2` System (NixOS, PipeWire, `balo` Rust orchestrator) · `Level 3` Experience (Niri, AGS4/Astal, Libadwaita Settings).

**Keybindings (`Mod` = Super):** `Mod+Space` Balo Omni-Bar · `Mod+Return` Ghostty · `Mod+W` Browser · `Mod+Q` Close · `Mod+H/L` Move ribbon · `Mod+R` Cycle width · `Mod+Shift+V` Float · `Mod+Shift+D` Dark/Light · `Mod+Shift+/` Overlay.

</details>

---

## Contributing, Security & License

- **Docs:** [`docs/INDEX.md`](./docs/INDEX.md) · [`CONTRIBUTING.md`](./CONTRIBUTING.md) · [`SECURITY.md`](./SECURITY.md)
- **Fork note:** Replace repository URLs in `system/core/branding.nix`, `platform/installer/scripts/balonix-install`, `system/core/balonix-cli.nix`, and `flake.nix`.
- **Author:** Aleksander Sebalo ([@Saschlik](https://github.com/Saschlik)) · **License:** [GPL-3.0](./LICENSE) ([asset compliance](./docs/legal/LICENSES_AND_COMPLIANCE.md))
