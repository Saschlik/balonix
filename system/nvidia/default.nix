# ── BalonixOS — Graphics & NVIDIA GPU (Level 2) ─────────────────────────
#
# Option-driven via `balonix.hardware.nvidia.enable` (Default: true)
# and `balonix.hardware.nvidia.powerLimit`.
# On AMD Radeon, Intel Arc/iGPU, or ARM64 systems, setting
# `balonix.hardware.nvidia.enable = false;` enables pure Mesa/Vulkan graphics.

{ config, pkgs, lib, ... }:

{
  config = lib.mkMerge [
    {
      hardware.graphics.enable = true;
    }

    (lib.mkIf config.balonix.hardware.nvidia.enable {
      services.xserver.videoDrivers = [ "nvidia" ];

      hardware.nvidia = {
        open = false;                  # Proprietary driver mandatory for Pascal
        gsp.enable = false;            # Pascal has no GSP (black screen if enabled)
        modesetting.enable = true;     # Essential for Niri / Wayland
        powerManagement.enable = true; # Fixes immediate wakeup on suspend
        package = config.boot.kernelPackages.nvidiaPackages.legacy_580;
      };

      environment.systemPackages = [ pkgs.nvidia-vaapi-driver ];

      environment.variables = {
        LIBVA_DRIVER_NAME = "nvidia";
        NVD_BACKEND = "direct";
      } // (lib.optionalAttrs config.balonix.browser.firefox.disableRddSandbox {
        MOZ_DISABLE_RDD_SANDBOX = "1";
      });

      # ── GPU power limit service ─────────────────────────────────────────
      systemd.services.nvidia-power-limit = lib.mkIf (config.balonix.hardware.nvidia.powerLimit != null) {
        description = "Increase NVIDIA GPU Power Limit";
        wantedBy = [ "multi-user.target" ];
        after = [ "systemd-modules-load.service" "local-fs.target" ];
        path = [ config.hardware.nvidia.package.bin ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = "${config.hardware.nvidia.package.bin}/bin/nvidia-smi -pl ${toString config.balonix.hardware.nvidia.powerLimit}";
        };
      };
    })
  ];
}
