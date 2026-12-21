{ config, lib, ... }:

let
  inherit (lib) mkOption types;
in
{
  options.balonix = {
    username = mkOption {
      type = types.str;
      default = "user";
      description = "Der primäre Systembenutzer für Balonix.";
    };

    userFullName = mkOption {
      type = types.str;
      default = config.balonix.username;
      description = "Vollständiger Name des Benutzers.";
    };

    timeZone = mkOption {
      type = types.str;
      default = "Europe/Berlin";
      description = "System-Zeitzone (z. B. Europe/Berlin, UTC, America/New_York).";
    };

    defaultLocale = mkOption {
      type = types.str;
      default = "en_US.UTF-8";
      description = "Standard-Locale für das System.";
    };

    keyboardLayout = mkOption {
      type = types.str;
      default = "de";
      description = "Tastatur-Layout für Konsole, Display Manager und Desktop.";
    };

    keyboardVariant = mkOption {
      type = types.str;
      default = "";
      description = "Tastatur-Variante (z. B. us, nodeadkeys, mac).";
    };

    defaultShell = mkOption {
      type = types.enum [ "fish" "zsh" "bash" "nushell" ];
      default = "fish";
      description = "Die standardmäßige interaktive Login-Shell für den Benutzer.";
    };

    personal = {
      repoPath = mkOption {
        type = types.str;
        default = "/etc/balonix";
        description = "Absoluter Pfad zum geklonten BalonixOS Basis-Repository.";
      };

      personalRepoPath = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "Optionaler Pfad zu einem separaten privaten Konfigurations-Repository (z. B. /etc/balonix-personal).";
      };

      packages = mkOption {
        type = types.listOf types.package;
        default = [];
        description = "Eine Liste von personalisierten Benutzer-GUI-Paketen (Level 3).";
      };

      # Veraltete Paket-Profile (No-Op-Kompatibilitätsstubs — ersetzt durch Erststart-Onboarding & balonix.personal.packages)
      profiles = {
        gaming = {
          enable = mkOption {
            type = types.bool;
            default = false;
            description = "Veraltete No-Op-Kompatibilitätsoption (durch Erststart-Onboarding & balonix.personal.packages ersetzt).";
          };
        };
        development = {
          enable = mkOption {
            type = types.bool;
            default = false;
            description = "Veraltete No-Op-Kompatibilitätsoption (durch Erststart-Onboarding & balonix.personal.packages ersetzt).";
          };
        };
        media = {
          enable = mkOption {
            type = types.bool;
            default = false;
            description = "Veraltete No-Op-Kompatibilitätsoption (durch Erststart-Onboarding & balonix.personal.packages ersetzt).";
          };
        };
        security = {
          enable = mkOption {
            type = types.bool;
            default = false;
            description = "Veraltete No-Op-Kompatibilitätsoption (durch Erststart-Onboarding & balonix.personal.packages ersetzt).";
          };
        };
        productivity = {
          enable = mkOption {
            type = types.bool;
            default = false;
            description = "Veraltete No-Op-Kompatibilitätsoption (durch Erststart-Onboarding & balonix.personal.packages ersetzt).";
          };
        };
      };

      # DNS-Caching (systemd-resolved)
      resolved = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Aktiviert den systemd-resolved DNS-Caching-Dienst.";
        };
      };

      # VPN- und IoT-Dienste
      nordvpn = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Aktiviert den NordVPN-OpenVPN-Dienst.";
        };
        server = mkOption {
          type = types.str;
          default = "<VPN_SERVER>";
          description = "Konfigurationsdatei des NordVPN-Servers.";
        };
        sha256 = mkOption {
          type = types.str;
          default = "";
          description = "SHA256 Hash der OpenVPN-Serverkonfiguration.";
        };

        # ── Phase 2: credentials path is now configurable ──────────────
        # Default: /run/agenix/nordvpn-creds (decrypted by agenix at boot).
        # The build resolves this at evaluation time, so the sandbox
        # never needs to access the credentials file.
        credsPath = mkOption {
          type = types.str;
          default = "/run/agenix/nordvpn-creds";
          description = ''
            Pfad zur NordVPN-Credentials-Datei (2 Zeilen: User + Pass).
            Empfohlen: /run/agenix/nordvpn-creds (BalonixOS Standard).
          '';
        };
      };
    };

    networking = {
      hostName = mkOption {
        type = types.str;
        default = "balonix";
        description = "Der System-Hostname.";
      };
      disableIPv6 = mkOption {
        type = types.bool;
        default = false;
        description = "Deaktiviert IPv6 systemweit.";
      };
      firewall = {
        allowedTCPPorts = mkOption {
          type = types.listOf types.port;
          default = [];
          description = "Zusätzliche benutzerdefinierte TCP-Ports in der Firewall.";
        };
        allowedUDPPorts = mkOption {
          type = types.listOf types.port;
          default = [];
          description = "Zusätzliche benutzerdefinierte UDP-Ports in der Firewall.";
        };
        vintagestory = {
          enable = lib.mkEnableOption "die Firewall-Ausnahme für den Vintage Story Server/Client (Port 42420)";
        };
      };
    };

    hardware = {
      openrgb = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Aktiviert OpenRGB Dienst und Steuerung.";
        };
      };
      zram = {
        memoryPercent = mkOption {
          type = types.ints.unsigned;
          default = 50;
          description = "Prozentsatz des RAMs, der als komprimierter ZRAM-Swap (macOS-Style Compressed Memory) reserviert wird.";
        };
      };
      nvidia = {
        enable = mkOption {
          type = types.bool;
          default = true;
          description = "Aktiviert den proprietären NVIDIA-Grafiktreiber (wird auf AMD-, Intel- und ARM-Systemen automatisch deaktiviert).";
        };
        powerLimit = mkOption {
          type = types.nullOr types.ints.positive;
          default = null;
          description = "Setzt das Nvidia GPU Power Limit in Watt beim Booten.";
        };
      };
      bluetooth = {
        enable = mkOption {
          type = types.bool;
          default = true;
          description = "Aktiviert den Bluetooth-Dienst und den Blueman-Manager.";
        };
      };
      tablet = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = ''
            Aktiviert generische Grafiktablett-Unterstützung (libinput, udev-Regeln
            und ein Treiber-Backend). Die Bildschirm-Zuordnung erfolgt in
            `settings/input.kdl` unter `input { tablet { … } }`.
          '';
        };

        driver = mkOption {
          type = types.enum [ "opentabletdriver" "kernel" ];
          default = "kernel";
          description = ''
            Treiber-Backend für Grafiktabletts:
              - "kernel" → Native Kernel-Treiber (`wacom`, `hid-uclogic`) + libinput.
                Kein Daemon, geringste Latenz, direkt von Niri unterstützt.
              - "opentabletdriver" → OpenTabletDriver (Userspace-Daemon, GUI,
                breite Markenunterstützung, per-App-Profile). Blacklistet die
                Kernel-Treiber `wacom` und `hid-uclogic`.
            Beide Backends schließen sich gegenseitig aus.
          '';
        };
      };
    };

    browser = {
      firefox = {
        disableRddSandbox = mkOption {
          type = types.bool;
          default = false;
          description = "Deaktiviert die RDD-Sandbox in Firefox (Pascal GPU Workaround).";
        };
      };
    };

    # -------------------------------------------------------------------------
    # Display-Konfiguration für Font-Rendering
    # -------------------------------------------------------------------------
    display = {
      type = mkOption {
        type = types.enum [ "lcd" "oled" "crt" ];
        default = "lcd";
        description = ''
          Der physische Display-Typ dieses Geräts. Beeinflusst das Font-Rendering:
            - "lcd"  → Subpixel-Rendering aktiv (RGB/BGR je nach Layout)
            - "oled" → Kein Subpixel-Rendering (OLED hat keine physischen Subpixel-Streifen)
            - "crt"  → Grayscale-Antialiasing (CRT hat runde Pixel)
        '';
      };

      subpixelLayout = mkOption {
        type = types.enum [ "rgb" "bgr" "vrgb" "vbgr" "none" ];
        default = "rgb";
        description = ''
          Das Subpixel-Layout deines LCD-Displays:
            - "rgb"  → Horizontale Streifen, Rot-Grün-Blau (die meisten Monitore)
            - "bgr"  → Horizontale Streifen, Blau-Grün-Rot (manche Samsung/Dell-Displays)
            - "vrgb" → Vertikale Streifen, Rot-Grün-Blau (manche Rotated Displays)
            - "vbgr" → Vertikale Streifen, Blau-Grün-Rot
            - "none" → Kein Subpixel-Rendering (z.B. bei OLED oder CRT automatisch gesetzt)
          Wird ignoriert wenn display.type = "oled" oder "crt".
        '';
      };

      hinting = mkOption {
        type = types.enum [ "hintnone" "hintslight" "hintmedium" "hintfull" ];
        default = "hintslight";
        description = ''
          Hinting-Intensität für Font-Rendering:
            - "hintnone"   → Kein Hinting (gut für HiDPI / Retina)
            - "hintslight" → Leichtes Hinting (empfohlen für normale Displays)
            - "hintmedium" → Mittleres Hinting
            - "hintfull"   → Maximales Hinting (für sehr niedrige DPI)
        '';
      };
    };

    # -------------------------------------------------------------------------
    # Balonix Immune System (Removed — kept as compatibility no-op stub; see ADR-0017 vision note)
    # -------------------------------------------------------------------------
    immune = {
      enable = mkOption {
        type = types.bool;
        default = false;
        description = "Veraltete No-Op-Option (`balo-immune` wurde entfernt und existiert nur noch als Konzeptnotiz in ADR-0017).";
      };

      scanIntervalMs = mkOption {
        type = types.ints.positive;
        default = 500;
        description = "Veraltete No-Op-Kompatibilitätsoption.";
      };

      autoFreezeSigstop = mkOption {
        type = types.bool;
        default = false;
        description = "Veraltete No-Op-Kompatibilitätsoption.";
      };

      fanotifyGate = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Veraltete No-Op-Kompatibilitätsoption.";
        };
        enforce = mkOption {
          type = types.bool;
          default = false;
          description = "Veraltete No-Op-Kompatibilitätsoption.";
        };
      };

      closureScanner = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Veraltete No-Op-Kompatibilitätsoption.";
        };
      };
    };

    # -------------------------------------------------------------------------
    # Frei erweiterbare modulare Benutzer-Blöcke (Nix ↔ GUI Semantik-Engine)
    # -------------------------------------------------------------------------
    custom = mkOption {
      type = types.attrsOf types.anything;
      default = {};
      description = "Vom Benutzer oder der Einstellungs-App semantisch erzeugte modulare Nix-Blöcke.";
    };
  };
}
