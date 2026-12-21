# BalonixOS Local Agent Memory

<!-- GENERATION_LOCK -->
Generation: <local-system-generation>
Profile: balonix-default
<!-- /GENERATION_LOCK -->

## Hardware & Environment Facts
- Distribution: BalonixOS (generic NixOS profile, host-specific facts resolved at runtime)
- Display & Shell: Niri (Wayland) + AGS4 / Astal GTK4 + Settings 2.0 (Libadwaita)
- Audio: PipeWire / WirePlumber + 7.1 HRTF Spatial Audio
- Inference Runtime: On-demand `llama-server` (`gemma-4-e2b` :8089, `embeddinggemma-2` :8090)

## Verified Managed Applications
- Core Desktop Stack: Ghostty, Firefox, LibreOffice/Zathura/Loupe, Thunar, OBS Studio, GIMP, Darktable, Balonix Settings 2.0

## Architecture Notes
- Settings 2.0 (`experience/settings/`): Native GTK4 / Libadwaita control center (`balonix-settings` / `balonix-settings2`).
- AI Multimodal & Context: Explicit opt-in Primary Selection / Clipboard (`ambient_context` tainting, ADR-0015 & ADR-0017).
- Security: `ProtectHome=tmpfs` on LLM daemons + `balo-immune v0 (experimental)` (`fanotify` + Landlock LSM + CVE closure scanner).
