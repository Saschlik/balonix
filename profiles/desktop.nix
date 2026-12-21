# BalonixOS Profile — Desktop Environment
# Enables Niri Wayland window manager, AGS/Astal UI, PipeWire audio, and desktop services.

{ config, pkgs, ... }:

{
  imports = [
    ./base.nix
    ../system/network/default.nix
    ../system/audio/default.nix
    ../system/hardware/tablet.nix
    ../system/niri/default.nix
    ../system/niri/home-manager.nix
    ../system/niri/desktop-tools.nix
    ../system/niri/mpv-wrapper.nix
    ../system/services/default.nix
    ../system/services/firmware.nix
    ../system/services/bluetooth.nix
    ../system/services/flatpak.nix
    ../system/services/printing.nix
    ../system/services/launcher.nix
    ../system/services/greetd.nix
    ../system/services/watchdog.nix
    ../system/services/balo-indexer.nix
    ../system/services/plan9-daemons.nix
    ../system/performance/default.nix
  ];

  # Enable desktop launcher by default
  balonix.launcher.enable = true;

  # Firmware updates (fwupd + GNOME Firmware) for all desktop instances.
  # UEFI capsule updates stay off by default (see system/services/firmware.nix).
  balonix.firmware.enable = true;
}
