# ── BalonixOS — LUKS + TPM2 Auto-Unlock ─────────────────────────────────
#
# Manages LUKS full-disk encryption and TPM2 automatic unlock at boot.
# Architecture: Level 1 — Platform / Foundation.
#
# Hardware-agnostisches Modul: Die konkreten `luks-<UUID>`-Gerätenamen werden
# pro Host über `balonix.platform.tpm2.devices` übergeben (z. B. in
# `hosts/desktop/default.nix` oder `hosts/desktop/local-install.nix`).
#
# See platform/storage/luks-tpm2.md for enrollment and recovery docs.

{ config, lib, ... }:

let
  cfg = config.balonix.platform.tpm2;
in
{
  options.balonix.platform.tpm2 = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Aktiviert TPM2-Unterstützung und automatisches Entsperren konfigurierter LUKS2-Volumes.";
    };

    devices = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [ ];
      description = "Liste der LUKS-Gerätenamen (z. B. \"luks-<UUID>\") für tpm2-device=auto in der Initrd.";
    };
  };

  config = lib.mkIf cfg.enable {
    security.tpm2.enable = true;

    boot.initrd.luks.devices = builtins.listToAttrs (
      map (devName: {
        name = devName;
        value = {
          crypttabExtraOpts = [
            "tpm2-device=auto"
            "tpm2-measure-pcr=yes"
          ];
        };
      }) cfg.devices
    );
  };
}
