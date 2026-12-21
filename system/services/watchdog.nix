# ── BalonixOS — Health-Verification & Rollback Watchdog Daemon ─────────
#
# Pillar 4: Transactional Safety & Autonomous Rollback
#
# Automatically probes core system health after activation.
# If a new generation fails or critical services crash within the initial
# probation window, it rolls back to the previous generation.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.services.watchdog;
  watchdogScript = pkgs.writeShellScriptBin "balonix-watchdog" (builtins.readFile ../../scripts/balonix-watchdog.sh);
in
{
  options.balonix.services.watchdog = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Enables the autonomous health-check and rollback watchdog.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = [
      watchdogScript
    ];

    systemd.services.balonix-rollback-watchdog = {
      description = "BalonixOS Health & Rollback Watchdog";
      wantedBy = [ "graphical.target" ];
      after = [ "display-manager.service" "greetd.service" ];
      serviceConfig = {
        Type = "simple";
        Restart = "no";
        ExecStart = "${watchdogScript}/bin/balonix-watchdog";
        TimeoutSec = "60s";
        StandardOutput = "journal";
        StandardError = "journal";
      };
      path = [
        pkgs.bash
        pkgs.coreutils
        pkgs.systemd
        pkgs.gawk
        pkgs.libnotify
        pkgs.nixos-rebuild
      ];
    };
  };
}
