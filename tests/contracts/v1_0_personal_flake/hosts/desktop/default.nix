{ lib, inputs, ... }:

{
  imports = [
    ./hardware-configuration.nix
    inputs.balonix.nixosModules.systemdBoot
    inputs.balonix.nixosModules.luksTpm2
    inputs.balonix.nixosModules.kernelStable
    inputs.balonix.nixosModules.contracts
    inputs.balonix.nixosModules.desktop
    inputs.balonix.nixosModules.nvidia
    inputs.balonix.nixosModules.llmAgent
    ../../settings/modules/06-apps/02-packages.nix
  ];

  balonix.username = "testuser";
  balonix.personal.repoPath = "/etc/balonix";
  balonix.personal.personalRepoPath = "/etc/balonix-personal";

  balonix.update = {
    channel = "alpha";
    activationMode = "auto";
    autoSnapshot = true;
    bootVerify.enable = true;
  };

  # Eingefrorene v1.0-ABI-Optionen (dürfen BalonixOS-Updates niemals brechen)
  balonix.personal.profiles.gaming.enable = false;
  balonix.immune.enable = false;

  networking.hostName = lib.mkDefault "balonix-contract-test";
}
