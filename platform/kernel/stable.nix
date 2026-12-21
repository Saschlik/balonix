# ── BalonixOS — Standard Kernel (Level 1) ─────────────────────────────────
#
# Uses the pinned NixOS standard kernel (`pkgs.linuxPackages`, currently 6.18 LTS)
# for maximum stability, deterministic driver builds (NVIDIA legacy_580), and
# zero regressions compared to bleeding-edge Zen/CachyOS kernels.
#
# Optional swap back in hosts/desktop/default.nix:
#   ../../platform/kernel/zen.nix or ../../platform/kernel/cachyos.nix

{ pkgs, ... }:

{
  boot.kernelPackages = pkgs.linuxPackages;
}
