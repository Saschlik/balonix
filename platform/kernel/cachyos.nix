# ── BalonixOS — CachyOS Kernel (planned) ───────────────────────────────
#
# NOT YET ACTIVE. This module is prepared for future use.
#
# To activate:
#   1. Add cachyos flake input to flake.nix
#   2. Change the kernel import in hosts/desktop/default.nix
#      from platform/kernel/zen.nix to platform/kernel/cachyos.nix
#   3. Rebuild and test
#
# Benefits over zen:
#   - BORE scheduler (better desktop responsiveness)
#   - LTO optimizations (smaller, faster kernel)
#   - Aggressive preemption settings
#
# Risks:
#   - External flake input = maintenance burden
#   - May introduce instability on NVIDIA hardware
#   - Not in nixpkgs = longer build times

{ config, pkgs, lib, ... }:

{
  # Placeholder — uncomment and adjust when cachyos flake input is added:
  # boot.kernelPackages = inputs.cachyos.packages.x86_64-linux.linux_cachyos;
}
