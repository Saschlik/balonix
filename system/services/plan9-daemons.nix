# ── BalonixOS — Plan-9-inspirierte OS-Daemons (Level 2, ADR-0022) ───────────
#
# Drei gehärtete User-Services für:
# 1. `balo-plumber`  — 3-Stufen Semantischer Universal-Router
# 2. `balo-factotum` — 100 % Deterministischer Zero-Trust-Key-Broker (ohne Netz!)
# 3. `balo-venti`    — Inhaltsadressierte Semantische Zeitmaschine

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.plan9;
  orchestratorBin = "/run/current-system/sw/bin/balonixos-orchestrator";
in
{
  options.balonix.plan9 = {
    enable = lib.mkEnableOption "Plan-9-inspired BalonixOS daemons (balo-plumber, balo-factotum, balo-venti)" // {
      default = true;
    };

    plumber.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Aktiviert den semantischen Universal-Router `balo-plumber`.";
    };

    factotum.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Aktiviert den deterministischen Zero-Trust-Key-Broker `balo-factotum`.";
    };

    factotum.agenixDir = lib.mkOption {
      type = lib.types.str;
      default = "/run/agenix";
      description = "Read-only Verzeichnis für Level-0-Secrets (Standard: /run/agenix).";
    };

    venti.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Aktiviert die inhaltsadressierte semantische Zeitmaschine `balo-venti`.";
    };
  };

  config = lib.mkIf cfg.enable {
    systemd.user.services.balo-plumber = lib.mkIf cfg.plumber.enable {
      description = "BalonixOS Plan 9 Semantic Universal Router (balo-plumber)";
      wantedBy = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      unitConfig = {
        ConditionPathExists = orchestratorBin;
      };
      path = with pkgs; [
        bash
        coreutils
        wl-clipboard
        xdg-utils
        zathura
        mpv
      ];
      serviceConfig = {
        ExecStart = "${pkgs.writeShellScript "start-balo-plumber" ''
          exec ${orchestratorBin} plumber daemon
        ''}";
        Restart = "on-failure";
        RestartSec = "2s";
        Slice = "app-graphical.slice";

        MemoryMax = "128M";
        MemoryHigh = "96M";
        MemorySwapMax = "0";
        UMask = "0077";
        ProtectSystem = "strict";
        TemporaryFileSystem = [ "/home" ];
        ReadWritePaths = [ "%t" ];
        BindPaths = [ "-%h/.local/state/balonix" ];
        BindReadOnlyPaths = [
          "-%h/.config/balonix"
          "-%h/Projects"
          "-%h/Documents"
          "-%h/Pictures"
          "-%h/Downloads"
          "-%h/Notizen"
        ];
        InaccessiblePaths = [
          "-/etc/ssh/agenix_ed25519"
          "-/run/agenix"
          "-/etc/balonix/level0-secrets"
          "-/etc/balonix/platform"
          "-/etc/balonix-personal/level0-secrets"
        ];
        PrivateTmp = true;
        ProtectKernelTunables = true;
        ProtectControlGroups = true;
        RestrictRealtime = true;
        LockPersonality = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        RestrictNamespaces = [ "cgroup" "ipc" "net" "uts" ];
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
        IPAddressDeny = "any";
        IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
      };
    };

    systemd.user.services.balo-factotum = lib.mkIf cfg.factotum.enable {
      description = "BalonixOS Plan 9 Deterministic Zero-Trust Key Broker (balo-factotum)";
      wantedBy = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      unitConfig = {
        ConditionPathExists = orchestratorBin;
      };
      path = with pkgs; [ bash coreutils ];
      serviceConfig = {
        ExecStart = "${pkgs.writeShellScript "start-balo-factotum" ''
          exec ${orchestratorBin} factotum daemon --agenix-dir ${lib.escapeShellArg cfg.factotum.agenixDir}
        ''}";
        Restart = "on-failure";
        RestartSec = "2s";
        Slice = "app-graphical.slice";

        MemoryMax = "64M";
        MemoryHigh = "48M";
        MemorySwapMax = "0";
        UMask = "0077";
        ProtectSystem = "strict";
        TemporaryFileSystem = [ "/home" ];
        ReadWritePaths = [ "%t" ];
        BindPaths = [ "-%h/.local/state/balonix" ];
        BindReadOnlyPaths = [
          "-%h/.config/balonix"
          "-${cfg.factotum.agenixDir}"
        ];
        InaccessiblePaths = [
          "-/etc/balonix/platform"
          "-/etc/balonix-personal/level0-secrets"
        ];
        PrivateTmp = true;
        ProtectKernelTunables = true;
        ProtectControlGroups = true;
        RestrictRealtime = true;
        LockPersonality = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        RestrictNamespaces = [ "cgroup" "ipc" "net" "uts" ];
        RestrictAddressFamilies = [ "AF_UNIX" ];
        IPAddressDeny = "any";
      };
    };

    systemd.user.services.balo-venti = lib.mkIf cfg.venti.enable {
      description = "BalonixOS Plan 9 Content-Addressed Semantic Time Machine (balo-venti)";
      wantedBy = [ "graphical-session.target" ];
      after = [ "graphical-session.target" ];
      partOf = [ "graphical-session.target" ];
      unitConfig = {
        ConditionPathExists = orchestratorBin;
      };
      path = with pkgs; [ bash coreutils btrfs-progs ];
      serviceConfig = {
        ExecStart = "${pkgs.writeShellScript "start-balo-venti" ''
          exec ${orchestratorBin} venti daemon
        ''}";
        Restart = "on-failure";
        RestartSec = "2s";
        Slice = "app-graphical.slice";

        MemoryMax = "256M";
        MemoryHigh = "192M";
        MemorySwapMax = "0";
        UMask = "0077";
        ProtectSystem = "strict";
        TemporaryFileSystem = [ "/home" ];
        ReadWritePaths = [ "%t" ];
        BindPaths = [
          "-%h/.local/share/balonix"
          "-%h/.local/state/balonix"
        ];
        BindReadOnlyPaths = [
          "-%h/Projects"
          "-%h/Documents"
          "-%h/Pictures"
          "-%h/Downloads"
          "-%h/Notizen"
          "-/.snapshots"
          "-/home/.snapshots"
          "-%h/.snapshots"
          "-%h/balonix-backups"
        ];
        InaccessiblePaths = [
          "-/etc/ssh/agenix_ed25519"
          "-/run/agenix"
          "-/etc/balonix/level0-secrets"
          "-/etc/balonix/platform"
          "-/etc/balonix-personal/level0-secrets"
        ];
        PrivateTmp = true;
        ProtectKernelTunables = true;
        ProtectControlGroups = true;
        RestrictRealtime = true;
        LockPersonality = true;
        NoNewPrivileges = true;
        CapabilityBoundingSet = "";
        AmbientCapabilities = "";
        RestrictNamespaces = [ "cgroup" "ipc" "net" "uts" ];
        RestrictAddressFamilies = [ "AF_UNIX" "AF_INET" "AF_INET6" ];
        IPAddressDeny = "any";
        IPAddressAllow = [ "127.0.0.1/32" "::1/128" ];
      };
    };
  };
}
