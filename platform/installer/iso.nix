# ── BalonixOS — Installer ISO ────────────────────────────────────────────
#
# Minimal bootable ISO for installing BalonixOS.
# Build with: nix build .#iso
#
# Uses NixOS's standard minimal ISO as base, plus BalonixOS installer tools.

{ config, pkgs, lib, modulesPath, ... }:

let
  balonixIsoSrc = lib.cleanSourceWith {
    src = ../..;
    filter = path: type:
      let
        rel = lib.removePrefix (toString ../.. + "/") (toString path);
        top = builtins.head (lib.splitString "/" rel);
        base = baseNameOf path;
      in
      !(builtins.elem top [
        ".git"
        "level0-secrets"
        "state"
        "target"
        ".direnv"
        "node_modules"
        ".agents"
        "AGENTS.md"
        ".zed"
        ".ruff_cache"
        ".hermes"
        "graphify-out"
      ])
      && !lib.hasPrefix "hosts/desktop" rel
      && base != "daemon.pid"
      && !(lib.hasPrefix "result" base)
      && (lib.cleanSourceFilter path type);
  };
in
{
  # ── Standard ISO profile ──────────────────────────────────────────────
  imports = [
    (modulesPath + "/installer/cd-dvd/installation-cd-minimal.nix")
    ../../system/core/branding.nix
  ];

  # ── ISO Image Metadata & Branding ────────────────────────────────────
  image.fileName = lib.mkForce "balonixos-26.12-x86_64.iso";
  isoImage.volumeID = "BALONIXOS";
  isoImage.appendToMenuLabel = " BalonixOS Live & Installer";

  # ── Installer scripts & clean offline repository on the ISO ───────────
  environment.etc."balonix-install".source = ./scripts/balonix-install;
  environment.etc."balonix-enroll-tpm2".source = ./scripts/balonix-enroll-tpm2;
  environment.etc."balonix-iso-src".source = balonixIsoSrc;

  # ── Extra tools & Installer Commands ──────────────────────────────────
  environment.systemPackages = with pkgs; [
    (writeShellScriptBin "balonix-install" (builtins.readFile ./scripts/balonix-install))
    (writeShellScriptBin "balonix-enroll-tpm2" (builtins.readFile ./scripts/balonix-enroll-tpm2))
    git
    btop
    gum
    jq
    pciutils
    parted
    cryptsetup
    btrfs-progs
    tpm2-tools
    sbctl
  ];

  # ── Zero-Jargon Willkommens-Banner auf tty1 ───────────────────────────
  environment.interactiveShellInit = ''
    if [ "$(tty 2>/dev/null)" = "/dev/tty1" ]; then
      if command -v gum >/dev/null 2>&1; then
        gum style --foreground 212 --border double --margin "1 2" --padding "1 2" \
          "🌸 Herzlich willkommen beim BalonixOS Live-System!" \
          "Tippen Sie 'balonix-install' ein, um die Installation zu starten."
      else
        echo "=========================================================="
        echo " 🌸 Herzlich willkommen beim BalonixOS Live-System!"
        echo " Tippen Sie 'balonix-install' ein, um die Installation zu starten."
        echo "=========================================================="
      fi
    fi
  '';

  # ── State version ─────────────────────────────────────────────────────
  system.stateVersion = "26.11";
}
