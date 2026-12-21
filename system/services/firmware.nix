# ── BalonixOS Firmware Updates (fwupd / GNOME Firmware) ─────────────────
#
# Backend for `gnome-firmware` (GUI) on top of `fwupd`.
#
# Security profile:
#   • fwupd updates device firmware (NVMe/SSD, docking stations, USB hubs,
#     fingerprint readers, Thunderbolt …) via LVFS. Vendor firmware is
#     signed; fwupd verifies the signature against built-in trusted keys
#     before flashing.
#   • UEFI/BIOS capsule updates are OFF by default
#     (`balonix.firmware.uefiCapsule.enable = false`):
#       - A BIOS update changes TPM2 PCRs 0/1/2/3 → `systemd-pcrlock` no
#         longer releases LUKS (passphrase fallback, re-binding required).
#       - With Secure Boot (Lanzaboote, own keys), `fwupdx64.efi` must be
#         signed with the sbctl keys too, otherwise the UEFI cannot execute
#         the capsule.
#       - A broken/interrupted update can brick the mainboard.
#     If you consciously want it: opt-in + checklist in docs/development/firmware.md.
#
# Disable the whole module: `balonix.firmware.enable = false`.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.firmware;
in
{
  options.balonix.firmware = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = "Enables fwupd (firmware update daemon) and GNOME Firmware as GUI.";
    };

    uefiCapsule = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = false;
        description = ''
          Allows UEFI/BIOS capsule updates via fwupd.
          Warning: changes TPM2 PCRs and can invalidate automatic LUKS unlock
          (systemd-pcrlock / Secure Boot). Only enable with a recovery
          passphrase at hand and the checklist in docs/development/firmware.md.
        '';
      };
    };
  };

  config = lib.mkIf cfg.enable {
    services.fwupd = {
      enable = true;

      daemonSettings.DisabledPlugins = lib.mkDefault (
        lib.optionals (!cfg.uefiCapsule.enable) [ "uefi_capsule" ]
      );
    };

    # GUI for fwupd (replaces the former entry in system/niri/desktop-tools.nix
    # so that app and backend are always enabled/disabled together). fwupd
    # itself is already added to systemPackages by the NixOS module.
    environment.systemPackages = [ pkgs.gnome-firmware ];
  };
}
