# ── BalonixOS — Flatpak Service ──────────────────────────────────────────
#
# Enables Flatpak package manager and automatically configures the Flathub
# repository so users can install graphical apps effortlessly without terminal setup.

{ config, pkgs, lib, ... }:

{
  services.flatpak.enable = true;

  # Auto-add Flathub repository on boot if not already present
  systemd.services.flatpak-repo-flathub = {
    description = "Configure Flathub repository for Flatpak";
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${pkgs.flatpak}/bin/flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo";
      RemainAfterExit = true;
    };
  };
}
