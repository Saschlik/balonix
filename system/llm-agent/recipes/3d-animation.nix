# ── BalonixOS Capability Recipe: 3D Animation & VFX Workstation ────────────
# Kompletter Blender 3D & VFX Render-Stack mit Hardwarebeschleunigung
# (Vulkan, CUDA/OptiX, ROCm/HIP) und KI-Denoisern.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.recipes.animation3d;
in
{
  options.balonix.recipes.animation3d = {
    enable = lib.mkEnableOption "3D Animation, Modeling & VFX Render Stack";
  };

  config = lib.mkIf cfg.enable {
    # ── 1. 3D-Software & Visualisierungs-Tools ───────────────────────────
    environment.systemPackages = with pkgs; [
      blender                      # 3D Creation Suite (Modeling, Rigging, VFX)
      meshlab                      # 3D Mesh Bearbeitung & Bereinigung
      openimagedenoise             # Hochwertiger Intel/Open-Source KI-Render-Denoiser
      vulkan-tools                 # GPU Rendering Inspektion
    ];

    # ── 2. Hardware Render Acceleration ──────────────────────────────────
    hardware.graphics = {
      enable = true;
      enable32Bit = true;
    };
  };
}
