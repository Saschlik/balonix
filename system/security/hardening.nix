# ── BalonixOS — Level 2 Security Hardening (AppArmor, Rootless Containers, FIDO2) ──
#
# Adds defense-in-depth kernel & runtime defaults while explicitly preserving
# Balo (balonix-harness, balonix-llama-server, balonix-embed-server),
# Bubblewrap (`balonix-sandbox`), and rootless container workflows.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.security;
in
{
  options.balonix.security = {
    apparmor.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Aktiviert AppArmor LSM im Kernel als zusätzliche Schutzschicht.
        `killUnconfinedConfinables` bleibt bewusst deaktiviert, damit `balo`,
        `balonix-sandbox` (Bubblewrap) und laufende Desktop-Prozesse niemals
        unerwartet beendet werden.
      '';
    };

    containers.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Aktiviert rootless OCI-Container (Podman) als sicheren Container-Standard
        ohne privilegierten Root-Daemon (inkl. DNS-Auflösung und slirp4netns).
      '';
    };

    fido2.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Aktiviert Unterstützung für offene FIDO2/WebAuthn-Hardware-Sicherheitsschlüssel
        (udev-Regeln + libfido2 für LUKS2, OpenSSH ed25519-sk und Browser).
      '';
    };

    cryptoTools.enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Installiert moderne kryptografische CLI-Werkzeuge (`age`) als Basis für
        krypto-agile Verschlüsselung und kommende hybride Post-Quantum-Empfänger.
      '';
    };
  };

  config = lib.mkMerge [
    # ── 1. AppArmor LSM (Balo- & Bubblewrap-kompatibel) ────────────────────
    (lib.mkIf cfg.apparmor.enable {
      security.apparmor = {
        enable = true;
        # Niemals laufende unkonfinierte Desktop-/Balo-Prozesse zwangsbeenden
        killUnconfinedConfinables = false;
        packages = with pkgs; [
          apparmor-profiles
        ];
      };
    })

    # ── 2. Rootless OCI Containers (Podman ohne Root-Daemon) ───────────────
    (lib.mkIf cfg.containers.enable {
      virtualisation.containers.enable = true;
      virtualisation.podman = {
        enable = true;
        dockerCompat = lib.mkDefault (!config.virtualisation.docker.enable);
        defaultNetwork.settings.dns_enabled = true;
      };

      environment.systemPackages = with pkgs; [
        slirp4netns
        fuse-overlayfs
      ];
    })

    # ── 3. FIDO2 / WebAuthn Hardware-Token-Unterstützung ───────────────────
    (lib.mkIf cfg.fido2.enable {
      services.udev.packages = with pkgs; [
        libfido2
      ];
      environment.systemPackages = with pkgs; [
        libfido2
      ];
    })

    # ── 4. Krypto-Agile Werkzeuge (age CLI) ─────────────────────────────────
    (lib.mkIf cfg.cryptoTools.enable {
      environment.systemPackages = with pkgs; [
        age
      ];
    })
  ];
}
