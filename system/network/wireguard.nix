# ── BalonixOS — Post-Quantum-Ready WireGuard VPN Module (Level 2) ────────
#
# Declarative WireGuard configuration supporting agenix-decrypted runtime
# private keys (`/run/agenix/...`) and optional 256-bit symmetric pre-shared
# keys (`presharedKeyFile`) for post-quantum defense-in-depth alongside Curve25519.
# Never stores plaintext keys in Nix or Git.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.networking.wireguard;

  genPskScript = pkgs.writeShellScriptBin "balonix-wg-gen-psk" ''
    set -euo pipefail
    echo "# Erzeuge einen 256-Bit WireGuard Pre-Shared Key (Post-Quantum-Zusatzschicht) ..." >&2
    echo "# Speichere die Ausgabe ausschließlich verschlüsselt über agenix (Level 0)!" >&2
    exec ${pkgs.wireguard-tools}/bin/wg genpsk
  '';
in
{
  options.balonix.networking.wireguard = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Aktiviert ein deklaratives WireGuard-VPN-Interface (`networking.wg-quick`)
        mit Laufzeit-Schlüsselpfaden (`/run/agenix/...`) und optionalem 256-Bit
        Pre-Shared-Key als Post-Quantum-Schutzschicht.
      '';
    };

    interfaceName = lib.mkOption {
      type = lib.types.str;
      default = "wg0";
      description = "Name der WireGuard-Netzwerkschnittstelle (Standard: wg0).";
    };

    addresses = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [];
      description = "Lokale Tunnel-IP-Adressen mit CIDR-Prefix (z. B. IPv4 und IPv6).";
    };

    dns = lib.mkOption {
      type = lib.types.listOf lib.types.str;
      default = [];
      description = "Optionale DNS-Server für den aktiven WireGuard-Tunnel.";
    };

    privateKeyFile = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = ''
        Absoluter Laufzeit-Pfad zum entschlüsselten privaten WireGuard-Schlüssel
        (z. B. unter `/run/agenix/`). Niemals Klartext im Repository ablegen.
      '';
    };

    listenPort = lib.mkOption {
      type = lib.types.nullOr lib.types.int;
      default = null;
      description = "Optionaler lokaler UDP-Listen-Port für eingehende WireGuard-Pakete.";
    };

    peer = {
      publicKey = lib.mkOption {
        type = lib.types.str;
        default = "";
        description = "Öffentlicher WireGuard-Schlüssel des Gegenstellen-Peers.";
      };

      endpoint = lib.mkOption {
        type = lib.types.str;
        default = "";
        description = "Host:Port-Endpunkt des WireGuard-Peers.";
      };

      presharedKeyFile = lib.mkOption {
        type = lib.types.nullOr lib.types.str;
        default = null;
        description = ''
          Optionaler absoluter Laufzeit-Pfad zu einem 256-Bit symmetrischen
          Pre-Shared-Key (Post-Quantum-Hardening), entschlüsselt über agenix.
        '';
      };

      allowedIPs = lib.mkOption {
        type = lib.types.listOf lib.types.str;
        default = [ "0.0.0.0/0" "::/0" ];
        description = "Über den Tunnel geroutete Zielnetze.";
      };

      persistentKeepalive = lib.mkOption {
        type = lib.types.int;
        default = 25;
        description = "Keepalive-Intervall in Sekunden für NAT-Traversal (0 = deaktiviert).";
      };
    };
  };

  config = lib.mkMerge [
    # Standard-Werkzeuge für WireGuard & PQ-PSK-Erzeugung stets verfügbar halten
    {
      environment.systemPackages = with pkgs; [
        wireguard-tools
        genPskScript
      ];
    }

    (lib.mkIf cfg.enable {
      assertions = [
        {
          assertion = cfg.privateKeyFile != null && lib.hasPrefix "/" cfg.privateKeyFile;
          message = "balonix.networking.wireguard.privateKeyFile muss ein absoluter Laufzeit-Pfad (z. B. unter /run/agenix/) sein.";
        }
        {
          assertion = cfg.addresses != [];
          message = "balonix.networking.wireguard.addresses darf bei aktiviertem Tunnel nicht leer sein.";
        }
        {
          assertion = cfg.peer.publicKey != "";
          message = "balonix.networking.wireguard.peer.publicKey muss gesetzt sein.";
        }
        {
          assertion = cfg.peer.endpoint != "";
          message = "balonix.networking.wireguard.peer.endpoint muss gesetzt sein.";
        }
        {
          assertion = cfg.peer.presharedKeyFile == null || lib.hasPrefix "/" cfg.peer.presharedKeyFile;
          message = "balonix.networking.wireguard.peer.presharedKeyFile muss null oder ein absoluter Laufzeit-Pfad sein.";
        }
      ];

      networking.wg-quick.interfaces.${cfg.interfaceName} = {
        address = cfg.addresses;
        dns = cfg.dns;
        privateKeyFile = cfg.privateKeyFile;
        listenPort = cfg.listenPort;
        peers = [
          (
            {
              publicKey = cfg.peer.publicKey;
              endpoint = cfg.peer.endpoint;
              allowedIPs = cfg.peer.allowedIPs;
              persistentKeepalive = cfg.peer.persistentKeepalive;
            }
            // lib.optionalAttrs (cfg.peer.presharedKeyFile != null) {
              presharedKeyFile = cfg.peer.presharedKeyFile;
            }
          )
        ];
      };

      # Auf agenix-Mount warten, bevor wg-quick Laufzeit-Schlüssel einliest
      systemd.services."wg-quick-${cfg.interfaceName}" = {
        after = [ "run-agenix.d.mount" ];
        wants = [ "run-agenix.d.mount" ];
      };
    })
  ];
}
