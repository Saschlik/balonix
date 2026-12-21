# ── BalonixOS — Security Modules Entrypoint ─────────────────────────────

{ config, pkgs, lib, ... }:

{
  imports = [
    ./sandbox.nix
    ./app-sandbox.nix
    ./hardening.nix
    ./rebuild.nix
    ./lockscreen.nix
    ./boot-verify.nix
  ];

  # Hardened whitelist: Never permit privilege-elevation tools (balonix-sudo, uac, rebuild)
  # to be marked as pre-approved scripts for automated unsandboxed execution.
  balonix.contracts.scripts.allowedScripts = lib.mkForce [
    "scripts/theme_matugen/theme_ctl.sh"
    "scripts/audio/set_surround_profile.py"
    "scripts/desktop_apps/balonix_event_daemon.py"
    "scripts/desktop_apps/settings_backend.py"
    "scripts/drives/drive_manager.sh"
    "scripts/dev/dev-check.sh"
  ];
}
