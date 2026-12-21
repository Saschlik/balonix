{ config, pkgs, lib, ... }:

{
  # VPN Toggle Script (can be utilized by local VPN services)
  environment.systemPackages = with pkgs; lib.mkIf (config.balonix.personal.nordvpn.enable) [
    (writeShellScriptBin "vpn-toggle" ''
      if systemctl is-active --quiet openvpn-nordvpn.service; then
        sudo systemctl stop openvpn-nordvpn.service
        echo "VPN getrennt."
      else
        sudo systemctl start openvpn-nordvpn.service
        echo "VPN verbunden."
      fi
    '')
  ];

  # NordVPN (via OpenVPN TCP) Integration
  #
  # Credentials source: configured via balonix.personal.nordvpn.credsPath.
  # Phase 2 default: /run/agenix/nordvpn-creds (decrypted at boot by
  # agenix). The path is resolved at Nix evaluation time, NOT at build
  # time inside a sandbox. This means the .ovpn file references the
  # final runtime path, and the file is only read when OpenVPN starts.
  #
  # No more sandbox-blocking runCommand script. No more fallback dance.
  # The path lives in Nix config, the decrypted file lives in RAM.
  services.openvpn.servers.nordvpn = lib.mkIf config.balonix.personal.nordvpn.enable {
    config = ''
      config ${pkgs.runCommand "nordvpn.ovpn" {} ''
        # Use | as sed delimiter because the credsPath contains /.
        sed 's|^auth-user-pass.*|auth-user-pass ${config.balonix.personal.nordvpn.credsPath}|' ${pkgs.fetchurl {
          url = "https://downloads.nordcdn.com/configs/files/ovpn_tcp/servers/${config.balonix.personal.nordvpn.server}";
          sha256 = config.balonix.personal.nordvpn.sha256;
        }} > $out
      ''}
      script-security 2
      up ${pkgs.update-systemd-resolved}/libexec/openvpn/update-systemd-resolved
      down ${pkgs.update-systemd-resolved}/libexec/openvpn/update-systemd-resolved
      down-pre
    '';
    autoStart = true;
    updateResolvConf = false;
  };

  # ── Fix: OpenVPN must wait for agenix to mount /run/agenix/ ─────────
  # Without this, OpenVPN races agenix at boot — agenix hasn't
  # decrypted the credential file yet, so OpenVPN fails with
  # "No such file or directory" and hits the start-limit.
  systemd.services.openvpn-nordvpn = lib.mkIf config.balonix.personal.nordvpn.enable {
    after = [ "run-agenix.d.mount" ];
    wants = [ "run-agenix.d.mount" ];
  };

  # Sudo permissions for VPN control
  security.sudo.extraRules = lib.mkIf config.balonix.personal.nordvpn.enable [
    {
      users = [ config.balonix.username ];
      commands = [
        {
          command = "/run/current-system/sw/bin/systemctl start openvpn-nordvpn.service";
          options = [ "NOPASSWD" ];
        }
        {
          command = "/run/current-system/sw/bin/systemctl stop openvpn-nordvpn.service";
          options = [ "NOPASSWD" ];
        }
        {
          command = "/run/current-system/sw/bin/systemctl restart openvpn-nordvpn.service";
          options = [ "NOPASSWD" ];
        }
      ];
    }
  ];
}