# ── BalonixOS — System Services ─────────────────────────────────────────
#
# Core system services: hostname, timezone, locale, shell, Nix config,
# auto-update timer, udev rules.
# All option-driven via balonix.* NixOS options.

{ config, pkgs, lib, ... }:

let
  updateRepo =
    if config.balonix.personal.personalRepoPath != null
    then config.balonix.personal.personalRepoPath
    else config.balonix.personal.repoPath;
  personalHome = "/home/${config.balonix.username}/balonix-personal";
  osHome = "/home/${config.balonix.username}/balonixOS";

  balonixAutoUpdate = pkgs.writeShellApplication {
    name = "balonix-auto-update";
    runtimeInputs = with pkgs; [ bash coreutils git gnugrep jq nix ];
    text = ''
      set -euo pipefail

      TARGET_REPO="${updateRepo}"
      if [ ! -d "$TARGET_REPO" ] && [ -d "${personalHome}" ]; then
        TARGET_REPO="${personalHome}"
      fi
      REAL_REPO=$(readlink -f "$TARGET_REPO" 2>/dev/null || echo "$TARGET_REPO")

      if [ ! -d "$REAL_REPO" ] || [ ! -f "$REAL_REPO/flake.nix" ]; then
        echo "[balonix] Kein Flake-Verzeichnis unter $REAL_REPO gefunden — Auto-Update übersprungen."
        exit 0
      fi

      LOCK_FILE="$REAL_REPO/flake.lock"
      LOCK_BACKUP=""
      COMMITTED=false

      cleanup() {
        local rc=$?
        if [ "$rc" -ne 0 ] && [ -n "$LOCK_BACKUP" ] && [ -f "$LOCK_BACKUP" ] && [ "$COMMITTED" != true ]; then
          cp -f "$LOCK_BACKUP" "$LOCK_FILE" 2>/dev/null || true
          echo "[balonix] Update fehlgeschlagen; flake.lock wurde zurückgesetzt." >&2
        fi
        [ -n "$LOCK_BACKUP" ] && rm -f "$LOCK_BACKUP" 2>/dev/null || true
        exit "$rc"
      }
      trap cleanup EXIT INT TERM

      if [ -f "$LOCK_FILE" ]; then
        LOCK_BACKUP=$(mktemp /tmp/balonix-autoupdate-lock-XXXXXX)
        cp -f "$LOCK_FILE" "$LOCK_BACKUP"
      fi

      has_balonix=false
      if [ -f "$LOCK_FILE" ] && jq -e '.nodes.root.inputs.balonix // empty' "$LOCK_FILE" >/dev/null 2>&1; then
        has_balonix=true
      elif grep -Eq '(^|[[:space:].])balonix[[:space:]]*=' "$REAL_REPO/flake.nix" 2>/dev/null; then
        has_balonix=true
      fi

      if [ "$has_balonix" = true ]; then
        nix --extra-experimental-features "nix-command flakes" flake update balonix --flake "$REAL_REPO"
      else
        nix --extra-experimental-features "nix-command flakes" flake update --flake "$REAL_REPO"
      fi

      if ! (
        nix --extra-experimental-features "nix-command flakes" build \
          "$REAL_REPO#nixosConfigurations.${config.networking.hostName}.config.system.build.toplevel" --no-link 2>/dev/null \
        || nix --extra-experimental-features "nix-command flakes" build \
          "$REAL_REPO#nixosConfigurations.desktop.config.system.build.toplevel" --no-link
      ); then
        exit 1
      fi

      COMMITTED=true
      echo "[balonix] Update erfolgreich gebaut. Mit \"balonix apply\" aktivieren."
    '';
  };
in
{
  # ── Identity ──────────────────────────────────────────────────────────
  networking.hostName = config.balonix.networking.hostName;
  time.timeZone = lib.mkDefault config.balonix.timeZone;

  # ── Locale ────────────────────────────────────────────────────────────
  i18n.defaultLocale = lib.mkDefault config.balonix.defaultLocale;
  i18n.inputMethod.enable = lib.mkForce false;
  i18n.extraLocaleSettings = {
    LC_ADDRESS = lib.mkDefault config.balonix.defaultLocale;
    LC_IDENTIFICATION = lib.mkDefault config.balonix.defaultLocale;
    LC_MEASUREMENT = lib.mkDefault config.balonix.defaultLocale;
    LC_MONETARY = lib.mkDefault config.balonix.defaultLocale;
    LC_NAME = lib.mkDefault config.balonix.defaultLocale;
    LC_NUMERIC = lib.mkDefault config.balonix.defaultLocale;
    LC_PAPER = lib.mkDefault config.balonix.defaultLocale;
    LC_TELEPHONE = lib.mkDefault config.balonix.defaultLocale;
    LC_TIME = lib.mkDefault config.balonix.defaultLocale;
  };

  # ── Shell ─────────────────────────────────────────────────────────────
  users.defaultUserShell =
    if config.balonix.defaultShell == "zsh" then pkgs.zsh
    else if config.balonix.defaultShell == "bash" then pkgs.bash
    else if config.balonix.defaultShell == "nushell" then pkgs.nushell
    else pkgs.fish;
  programs.fish = {
    enable = true;
    shellInit = ''
      fish_add_path -g $HOME/.npm-global/bin
    '';
  };
  programs.bash.interactiveShellInit = ''
    if [ -r "$HOME/.config/bash/balonix.bashrc" ]; then
      source "$HOME/.config/bash/balonix.bashrc"
    fi
  '';
  programs.zsh.enable = config.balonix.defaultShell == "zsh";
  programs.starship.enable = true;

  # ── Nix settings ──────────────────────────────────────────────────────
  nix.settings.experimental-features = [ "nix-command" "flakes" ];
  nix.settings.trusted-users = [ "root" "@wheel" ];
  nix.settings.auto-optimise-store = true;

  # Zusätzliche binäre Caches für Desktop-Komponenten (Niri Compositor, Affinity/Creator Tools).
  # Gewährleistet Cache-Hits auf allen Maschinen (inkl. frischer Installationen) ohne interaktive Abfrage.
  nix.settings.extra-substituters = [
    "https://niri.cachix.org"
    "https://cache.forall.systems"
  ];
  nix.settings.extra-trusted-public-keys = [
    "niri.cachix.org-1:Wv0OmO7PsuocRKzfDoJ3mulSl7Z6oezYhGhR+3W2964="
    "cache.forall.systems:5PmD7QO4MSF8YgyRZtkSGXRDo96H3bybIf2SsQh8ScI="
  ];

  nix.gc = {
    automatic = true;
    dates = "weekly";
    options = "--delete-older-than 31d";
  };

  # ── Auto-update timer ─────────────────────────────────────────────────
  # Updates BalonixOS flake input (`balonix`) and tests build in background.
  # NEVER performs an automatic switch — following Grundregel #1, only
  # the user decides when to switch via `balonix apply`.
  systemd.services.flake-auto-update = {
    description = "BalonixOS Flake Update & Build Check";
    serviceConfig = {
      Type = "oneshot";
      User = config.balonix.username;
      Group = "users";
      NoNewPrivileges = true;
      PrivateTmp = true;
      ProtectSystem = "strict";
      ReadWritePaths = [
        "-${updateRepo}"
        "-${personalHome}"
        "-${osHome}"
      ];
      ExecStart = "${balonixAutoUpdate}/bin/balonix-auto-update";
    };
  };

  systemd.timers.flake-auto-update = {
    description = "Timer for automatic NixOS Flake Update";
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnCalendar = "0-*-1/3 04:00:00";  # Every 3 days at 4:00 AM
      Persistent = true;
      RandomizedDelaySec = "1h";
    };
  };

  # ── Udev rules ────────────────────────────────────────────────────────
  services.udev.extraRules = ''
    SUBSYSTEM=="hidraw", ATTRS{idVendor}=="3151", ATTRS{idProduct}=="5030", MODE="0660", GROUP="users"
  '';

  # ── Drive Monitor User Service ─────────────────────────────────────────
  systemd.user.services.balonix-drive-monitor = {
    description = "BalonixOS Automatic Drive & USB Monitor";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${pkgs.bash}/bin/bash ${config.balonix.personal.repoPath}/scripts/drives/drive_monitor.sh";
      Restart = "always";
      RestartSec = "3s";
    };
    path = [ pkgs.udisks2 pkgs.libnotify pkgs.glib pkgs.bash pkgs.util-linux ];
  };

  # ── Hardware Event Daemon (Display Hotplug, Audio Devices, Battery) ───
  systemd.user.services.balonix-event-daemon = {
    description = "BalonixOS Proactive Hardware & Display Event Daemon";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${pkgs.python3}/bin/python3 ${config.balonix.personal.repoPath}/scripts/desktop_apps/balonix_event_daemon.py";
      Restart = "always";
      RestartSec = "5s";
    };
    path = [ pkgs.python3 pkgs.libnotify pkgs.pipewire pkgs.glib ];
  };

  # ── Hardware Monitor Brightness Daemon (DDC/CI & I2C Control) ──────────
  systemd.user.services.balonix-brightness-daemon = {
    description = "BalonixOS Universal Hardware DDC/CI Brightness Daemon";
    wantedBy = [ "graphical-session.target" ];
    after = [ "graphical-session.target" ];
    serviceConfig = {
      ExecStart = "${pkgs.python3}/bin/python3 ${config.balonix.personal.repoPath}/scripts/desktop_apps/brightness_daemon.py";
      Restart = "always";
      RestartSec = "3s";
    };
    path = [ pkgs.python3 pkgs.ddcutil pkgs.libnotify pkgs.glib ];
  };

  # ── Color Management Daemon (ICC profiles & display calibration) ───────
  services.colord.enable = true;

  # ── State version ─────────────────────────────────────────────────────
  system.stateVersion = "25.11";
}
