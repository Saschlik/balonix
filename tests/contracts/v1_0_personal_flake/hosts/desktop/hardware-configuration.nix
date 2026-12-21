{ lib, modulesPath, ... }:

{
  imports = [ (modulesPath + "/installer/scan/not-detected.nix") ];

  fileSystems."/" = {
    device = "/dev/disk/by-label/BALONIXOS";
    fsType = "btrfs";
  };

  boot.initrd.availableKernelModules = [ "ahci" "nvme" ];
  nixpkgs.hostPlatform = lib.mkDefault "x86_64-linux";
}
