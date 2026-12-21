# BalonixOS Profile — Base System
# Minimal, headless/base configuration for any BalonixOS machine.

{ config, pkgs, lib, ... }:

{
  # Ensure base fonts, options, hotfixes, and packages are available
  imports = [
    ../system/core/options.nix
    ../system/core/compat.nix
    ../system/core/fonts.nix
    ../system/core/hotfixes.nix
    ../system/core/packages.nix
    ../system/core/nix-ld.nix
    ../system/core/branding.nix
    ../system/core/balonix-cli.nix
    ../system/core/repo-location.nix
    ../system/security/default.nix
  ];

  # Default base settings
  time.timeZone = lib.mkDefault config.balonix.timeZone;
  i18n.defaultLocale = lib.mkDefault config.balonix.defaultLocale;
}
