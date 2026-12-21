# ── BalonixOS — Bluetooth Service ──────────────────────────────────────────
#
# Enables Bluetooth daemon (bluez) and Blueman daemon (blueman-manager).
# All option-driven via balonix.hardware.bluetooth.enable option.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.hardware.bluetooth;
in
{
  config = lib.mkIf cfg.enable {
    hardware.bluetooth = {
      enable = true;
      powerOnBoot = true;
    };

    services.blueman.enable = true;
  };
}
