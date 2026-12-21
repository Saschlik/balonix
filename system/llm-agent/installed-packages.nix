# ── BalonixOS — Agent-Managed Packages ───────────────────────────────────
#
# Packages installed by the Local Agent via InstallApplications skill.
# The agent adds package names here, then triggers a rebuild.
# This file is managed by the agent — do not edit manually.

{ config, pkgs, lib, ... }:

{
  # Compatibility module for declarative system packages.
  # User-installed apps now live in settings/modules/06-apps/02-packages.nix (or personal.nix).
  environment.systemPackages = with pkgs; [
    # ── Agent-installed packages (start) ────────────────────────────────
    # ── Agent-installed packages (end) ──────────────────────────────────
  ];
}
