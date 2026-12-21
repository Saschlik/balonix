# ── BalonixOS — Bootloader (systemd-boot) ────────────────────────────────
#
# Manages the bootloader, EFI, kernel, initrd, and all kernel parameters.
# Extracted from system/modules/system/boot.nix for the platform layer.
#
# Architecture: Level 1 — Platform / Foundation.
# This module runs before any Level 2/3 services. If this breaks, the
# system doesn't boot.

{ config, pkgs, lib, ... }:

let
  balonixPlymouthTheme = pkgs.runCommand "balonix-plymouth-theme" { } ''
    mkdir -p $out/share/plymouth/themes/balonix
    cp ${pkgs.plymouth}/share/plymouth/themes/spinner/*.png $out/share/plymouth/themes/balonix/
    cp ${../../assets/logo/boot_logo.png} $out/share/plymouth/themes/balonix/watermark.png
    cp ${../../assets/logo/boot_logo.png} $out/share/plymouth/themes/balonix/header-image.png

    cat > $out/share/plymouth/themes/balonix/balonix.plymouth <<'EOF'
[Plymouth Theme]
Name=BalonixOS
Description=Official BalonixOS boot theme with custom bloom logo
ModuleName=two-step

[two-step]
Font=Cantarell 12
TitleFont=Cantarell Light 30
ImageDir=$out/share/plymouth/themes/balonix
DialogHorizontalAlignment=.5
DialogVerticalAlignment=.58
TitleHorizontalAlignment=.5
TitleVerticalAlignment=.38
HorizontalAlignment=.5
VerticalAlignment=.68
WatermarkHorizontalAlignment=.5
WatermarkVerticalAlignment=.38
Transition=fade
TransitionDuration=0.3
BackgroundStartColor=0x121316
BackgroundEndColor=0x121316
ProgressBarBackgroundColor=0x22242a
ProgressBarForegroundColor=0x7ebae4
DialogClearsFirmwareBackground=true
MessageBelowAnimation=true

[boot-up]
UseEndAnimation=false

[shutdown]
UseEndAnimation=false

[reboot]
UseEndAnimation=false
EOF
  '';
in
{
  # ── Bootloader ────────────────────────────────────────────────────────
  boot.loader.systemd-boot = {
    enable = lib.mkDefault true;
    consoleMode = "max";           # Highest resolution for the boot menu
    configurationLimit = lib.mkDefault 15; # Keep max 15 generations in /boot
  };
  boot.loader.efi.canTouchEfiVariables = true;

  # ── Kernel output ─────────────────────────────────────────────────────
  boot.consoleLogLevel = 0;        # Suppress kernel messages

  # ── Kernel modules (early KMS for NVIDIA) ─────────────────────────────
  # Loads the NVIDIA driver very early when NVIDIA is enabled so the LUKS prompt
  # gets full HDMI/DP resolution instead of VESA fallback.
  boot.initrd.kernelModules = lib.optionals (config.balonix.hardware.nvidia.enable or false) [
    "nvidia"
    "nvidia_modeset"
    "nvidia_uvm"
    "nvidia_drm"
  ];

  # ── Kernel parameters ─────────────────────────────────────────────────
  boot.kernelParams = [
    "quiet"
  ] ++ lib.optionals (config.balonix.hardware.nvidia.enable or false) [
    "nvidia_drm.modeset=1"
    "nvidia_drm.fbdev=1"
    "nvidia.NVreg_PreserveVideoMemoryAllocations=1"
    "nvidia.NVreg_EnableGpuFirmware=0"
  ];

  # ── Plymouth ──────────────────────────────────────────────────────────
  # Disabled: Plymouth grabs DRM in early initrd on Pascal (GTX 1080) before
  # DisplayPort link training finishes, locking DP-1 and DP-2 into 640x480.
  boot.plymouth.enable = false;
}
