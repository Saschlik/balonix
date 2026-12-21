# ── BalonixOS — Platform Contract (Level 1 Foundation) ───────────────────
# Pre-Approved Desktop Scripts & Security Boundary
#
# Declares the immutable whitelist of verified helper scripts permitted
# to run natively. Unlisted scripts are restricted to the bubblewrap sandbox
# (balonix-sandbox / run-in-jail).

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.contracts.scripts;
in
{
  options.balonix.contracts.scripts = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Enables verification of pre-approved system scripts and execution contracts.";
    };

    allowedScripts = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [
        "scripts/theme_matugen/theme_ctl.sh"
        "scripts/audio/set_surround_profile.py"
        "scripts/desktop_apps/balonix_event_daemon.py"
        "scripts/desktop_apps/settings_backend.py"
        "scripts/drives/drive_manager.sh"
        "scripts/dev/dev-check.sh"
      ];
      description = "Relative repository paths of verified scripts permitted without sandboxing.";
    };
  };

  config = lib.mkIf cfg.enable {
    # Expose pre-approved scripts registry as a machine-readable JSON contract in /etc
    environment.etc."balonix/contracts/pre-approved-scripts.json".text = builtins.toJSON {
      version = "1";
      description = "BalonixOS Pre-Approved Scripts Whitelist";
      allowed = cfg.allowedScripts;
    };
  };
}
