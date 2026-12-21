# ── BalonixOS Capability Recipes Registry ─────────────────────────────────
# Modulare System-Rezepte für den lokalen AI-Agenten (Coding Harness).
# Stellt deterministische Software-Stacks für Mediengestalter bereit.

{ config, pkgs, lib, ... }:

{
  imports = [
    ./streaming.nix
    ./design.nix
    ./audio-studio.nix
    ./3d-animation.nix
    ./video-production.nix
  ];
}
