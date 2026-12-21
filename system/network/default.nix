# ── BalonixOS — Network ─────────────────────────────────────────────────
#
# NetworkManager, DNS, SSH, firewall, IPv6.
# All option-driven — no hardcoded values.

{ config, pkgs, lib, ... }:

{
  imports = [
    ./wireguard.nix
  ];

  # ── NetworkManager + OpenVPN plugin ───────────────────────────────────
  networking.networkmanager = {
    enable = true;
    plugins = with pkgs; [
      networkmanager-openvpn
    ];
    dns = lib.mkIf config.balonix.personal.resolved.enable "systemd-resolved";
  };

  # ── DNS caching ───────────────────────────────────────────────────────
  services.resolved = {
    enable = config.balonix.personal.resolved.enable;
  };

  # ── SSH server ────────────────────────────────────────────────────────
  services.openssh = {
    enable = false;
  };

  # ── IPv6 (option-driven) ──────────────────────────────────────────────
  networking.enableIPv6 = !config.balonix.networking.disableIPv6;

  # ── Firewall ──────────────────────────────────────────────────────────
  networking.firewall = {
    enable = true;
    allowPing = true;
    allowedUDPPorts = (lib.optionals config.balonix.networking.firewall.vintagestory.enable [ 42420 ])
      ++ config.balonix.networking.firewall.allowedUDPPorts;
    allowedTCPPorts = (lib.optionals config.balonix.networking.firewall.vintagestory.enable [ 42420 ])
      ++ config.balonix.networking.firewall.allowedTCPPorts;
  };
}
