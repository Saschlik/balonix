# BalonixOS Generic Example Host (no private UUIDs, secrets, or personal overrides)
{ config, lib, ... }:

{
  imports = [
    ./hardware-configuration.nix
    ../../platform/boot/systemd-boot.nix
    ../../platform/storage/luks-tpm2.nix
    ../../platform/kernel/stable.nix
    ../../platform/contracts/pre-approved-scripts.nix
    ../../profiles/desktop.nix
    ../../system/nvidia/default.nix
    ../../system/llm-agent/runtime.nix
  ];

  balonix.username = lib.mkDefault "user";
  networking.hostName = lib.mkDefault "balonix";
}
