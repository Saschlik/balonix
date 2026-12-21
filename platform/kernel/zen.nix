# ── BalonixOS — Zen Kernel ──────────────────────────────────────────────
#
# The current kernel for BalonixOS. Optimized for desktop/gaming with
# better scheduling for interactive workloads.
#
# To switch kernel: change the import in hosts/desktop/default.nix
# from platform/kernel/zen.nix to platform/kernel/cachyos.nix.

{ config, pkgs, lib, ... }:

{
  # Zen Kernel (optimized for desktop and gaming)
  boot.kernelPackages = pkgs.linuxPackages_zen;
}
