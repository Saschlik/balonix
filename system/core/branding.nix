# ── BalonixOS — OS-Identität (Branding) ──────────────────────────────────
#
# Macht aus "NixOS" offiziell "BalonixOS":
#   - /etc/os-release, /etc/lsb-release, hostnamectl, fastfetch
#   - Einträge im Bootmenü (systemd-boot zeigt "BalonixOS …")
#
# ID_LIKE=nixos wird von NixOS automatisch gesetzt, sobald distroId ≠ "nixos".
# Damit erkennen Tools, die NixOS erwarten, das System weiterhin korrekt.

# ── BalonixOS — OS-Identität (Branding) ──────────────────────────────────
#
# Macht aus "NixOS" offiziell "BalonixOS":
#   - /etc/os-release, /etc/lsb-release, hostnamectl, fastfetch
#   - Freedesktop System-Icons (`distributor-logo-balonix`, `balonix-logo`)
#   - Einträge im Bootmenü (systemd-boot zeigt "BalonixOS …")
#
# ID_LIKE=nixos wird von NixOS automatisch gesetzt, sobald distroId ≠ "nixos".
# Damit erkennen Tools, die NixOS erwarten, das System weiterhin korrekt.

{ lib, pkgs, ... }:

let
  balonixBrandIcons = pkgs.runCommand "balonix-brand-icons" { } ''
    mkdir -p $out/share/icons/hicolor/scalable/apps
    mkdir -p $out/share/icons/hicolor/256x256/apps

    cp ${../../assets/logo/logo_balonix_transparent.svg} $out/share/icons/hicolor/scalable/apps/distributor-logo-balonix.svg
    cp ${../../assets/logo/logo_balonix_transparent.svg} $out/share/icons/hicolor/scalable/apps/distributor-logo.svg
    cp ${../../assets/logo/logo_balonix_transparent.svg} $out/share/icons/hicolor/scalable/apps/balonix-logo.svg
    cp ${../../assets/logo/logo_balonix_transparent.svg} $out/share/icons/hicolor/scalable/apps/balonix.svg
    cp ${../../assets/logo/logo_balonix_transparent_mono.svg} $out/share/icons/hicolor/scalable/apps/balonix-logo-symbolic.svg

    cp ${../../assets/logo/boot_logo.png} $out/share/icons/hicolor/256x256/apps/distributor-logo-balonix.png
    cp ${../../assets/logo/boot_logo.png} $out/share/icons/hicolor/256x256/apps/balonix-logo.png
  '';
in
{
  system.nixos = {
    distroName = lib.mkDefault "BalonixOS";
    distroId   = lib.mkDefault "balonix";
    vendorName = lib.mkDefault "Balonix";
    vendorId   = lib.mkDefault "balonix";

    extraOSReleaseArgs = {
      LOGO              = "distributor-logo-balonix";
      HOME_URL          = "https://github.com/Saschlik/balonix";
      DOCUMENTATION_URL = "https://github.com/Saschlik/balonix/tree/alpha/docs";
      SUPPORT_URL       = "https://github.com/Saschlik/balonix/issues";
      BUG_REPORT_URL    = "https://github.com/Saschlik/balonix/issues";
      VENDOR_URL        = "https://github.com/Saschlik/balonix";
    };
  };

  environment.systemPackages = [ balonixBrandIcons ];
}
