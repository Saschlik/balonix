# ── BalonixOS — Secure Boot & Measured UKI (Level 1 Foundation) ─────────
#
# Option-gesteuertes Secure Boot mit Lanzaboote (signierte Unified Kernel Images)
# und Measured Boot (systemd-pcrlock).
#
# SICHERHEITSHINWEIS:
# Standardmäßig ist `enable = false`, bis über `sudo balonix-setup-secureboot`
# eigene Schlüssel erstellt und im UEFI Setup Mode (inkl. Microsoft Dual-Boot-
# Schlüsseln) registriert wurden. Ein vorzeitiges `enable = true` ohne Schlüssel
# unter `/var/lib/sbctl` würde den Build oder Boot blockieren.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.platform.secureBoot;

  setupHelper = pkgs.writeShellApplication {
    name = "balonix-setup-secureboot";
    runtimeInputs = with pkgs; [ coreutils gnugrep gawk sbctl systemd tpm2-tools util-linux ];
    text = ''
      set -euo pipefail

      if [ "''${EUID:-$(id -u)}" -ne 0 ]; then
        echo "Fehler: Bitte als Root ausführen: sudo balonix-setup-secureboot" >&2
        exit 1
      fi

      if [ ! -d /sys/firmware/efi/efivars ]; then
        echo "Fehler: System wurde nicht im UEFI-Modus gebootet (/sys/firmware/efi/efivars fehlt)." >&2
        exit 1
      fi

      echo "============================================================"
      echo " BalonixOS Secure Boot Einrichtung (Lanzaboote + sbctl)"
      echo "============================================================"
      echo ""
      bootctl status 2>/dev/null | grep -E "Secure Boot:|Setup Mode:|Current Boot Loader:|Measured" || true
      echo ""

      SB_BUNDLE="${cfg.pkiBundle}"
      if [ ! -d "$SB_BUNDLE/keys" ]; then
        echo "[1/3] Erzeuge neue Secure-Boot-Schlüssel in $SB_BUNDLE ..."
        sbctl create-keys
        echo "✓ Schlüssel erzeugt."
      else
        echo "[1/3] Secure-Boot-Schlüssel unter $SB_BUNDLE bereits vorhanden."
      fi
      echo ""

      echo "[2/3] Aktueller sbctl-Status:"
      sbctl status || true
      echo ""

      # SetupMode EFI variable ends with byte 0x01 when UEFI accepts key enrollment.
      SETUP_HEX=""
      for var in /sys/firmware/efi/efivars/SetupMode-*; do
        if [ -r "$var" ]; then
          SETUP_HEX=$(od -An -tx1 -v "$var" | awk '{print $NF}')
          break
        fi
      done

      if [ "$SETUP_HEX" = "01" ]; then
        echo "[3/3] UEFI befindet sich im SETUP MODE — Schlüssel können jetzt registriert werden!"
        echo ""
        echo "WICHTIG FÜR DUAL-BOOT & DESKTOP-HARDWARE:"
        echo "  Mit '--microsoft' bleiben Windows Boot Manager sowie GPU-/NVMe-OptionROMs"
        echo "  signaturfähig (verhindert schwarzen Bildschirm bei diskreten GPUs)."
        echo ""
        read -rp "Schlüssel jetzt mit Microsoft-Zertifikaten in das UEFI schreiben? [j/N] " ans
        if [[ "$ans" =~ ^[jJyY]$ ]]; then
          if sbctl enroll-keys --microsoft --firmware-builtin 2>/dev/null; then
            echo "✓ Schlüssel inkl. Microsoft & Firmware-Builtins registriert."
          else
            sbctl enroll-keys --microsoft
            echo "✓ Schlüssel inkl. Microsoft-Zertifikaten registriert."
          fi
          echo ""
          echo "Nächste Schritte:"
          echo "  1. In host/Konfiguration setzen: balonix.platform.secureBoot.enable = true;"
          echo "  2. Test-Build/Wechsel ausführen: sudo nixos-rebuild switch --flake ~/balonixOS#desktop"
          echo "  3. Signatur prüfen: sudo sbctl verify"
          echo "  4. Im UEFI Secure Boot aktivieren (bei ASUS/Desktop: OS Type = Windows UEFI Mode)"
          echo "  5. Nach Boot mit aktivem Secure Boot TPM2 per 'sudo balonix-enroll-tpm2 <LUKS-Gerät> --pcrlock --wipe-tpm2' härten."
        else
          echo "Übersprungen. Sie können später 'sudo sbctl enroll-keys --microsoft' ausführen."
        fi
      else
        echo "[3/3] UEFI ist NICHT im Setup Mode (User Mode aktiv)."
        echo ""
        echo "So wechseln Sie sicher in den UEFI Setup Mode:"
        echo "  1. Starten Sie in das UEFI/BIOS: systemctl reboot --firmware-setup"
        echo "  2. Bei Dual-Boot mit Windows BitLocker: VORHER BitLocker-Wiederherstellungsschlüssel sichern!"
        echo "  3. Unter Security / Boot -> Secure Boot:"
        echo "     • PK (Platform Key) löschen bzw. 'Reset to Setup Mode' wählen."
        echo "     • NICHT 'Clear All Secure Boot Keys' wählen, falls dadurch 'dbx' gelöscht wird."
        echo "     • Bei ASUS/Desktop-Mainboards: OS Type auf 'Windows UEFI Mode' stellen."
        echo "  4. Speichern (F10), neu starten und danach erneut ausführen:"
        echo "     sudo balonix-setup-secureboot"
      fi
    '';
  };
in
{
  options.balonix.platform.secureBoot = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Aktiviert Lanzaboote für signierte Unified Kernel Images (UKI) und Secure Boot.
        Erst aktivieren, nachdem Schlüssel unter `pkiBundle` erzeugt und im UEFI Setup Mode
        (mit `--microsoft` für Dual-Boot/OptionROMs) registriert wurden.
      '';
    };

    pkiBundle = lib.mkOption {
      type = lib.types.str;
      default = "/var/lib/sbctl";
      description = "Pfad zum sbctl-Schlüsselbund (db, PK, KEK).";
    };

    installTools = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Installiert sbctl, tpm2-tools und balonix-setup-secureboot auch vor der Aktivierung.";
    };

    measuredBoot = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = ''
          Aktiviert systemd-pcrlock Measured Boot unter Lanzaboote. Bindet LUKS-Freigaben
          kryptografisch an Firmware, signiertes UKI (Kernel/Initrd/Cmdline) und Secure Boot.
        '';
      };

      pcrs = lib.mkOption {
        type = lib.types.listOf (lib.types.enum [ 0 1 2 3 4 7 ]);
        default = [ 0 4 7 ];
        description = ''
          PCR-Register für die systemd-pcrlock TPM2-Policy (Standard: 0 = Firmware,
          4 = Bootloader + UKI, 7 = Secure-Boot-Zertifikate).
        '';
      };

      autoCryptenroll = {
        enable = lib.mkOption {
          type = lib.types.bool;
          default = false;
          description = "Aktualisiert das LUKS2-TPM2-Binding automatisch mit der pcrlock-Policy.";
        };

        device = lib.mkOption {
          type = lib.types.nullOr lib.types.str;
          default = null;
          description = "Optionaler Blockgerätepfad (/dev/disk/by-...) für autoCryptenroll.";
        };
      };
    };
  };

  config = lib.mkMerge [
    (lib.mkIf cfg.installTools {
      environment.systemPackages = with pkgs; [
        sbctl
        tpm2-tools
        setupHelper
        (writeShellScriptBin "balonix-enroll-tpm2" (builtins.readFile ../installer/scripts/balonix-enroll-tpm2))
      ];
    })

    (lib.mkIf cfg.enable {
      assertions = [
        {
          assertion = cfg.pkiBundle != "";
          message = "balonix.platform.secureBoot.pkiBundle darf nicht leer sein.";
        }
        {
          assertion = !cfg.measuredBoot.autoCryptenroll.enable || cfg.measuredBoot.autoCryptenroll.device != null;
          message = "balonix.platform.secureBoot.measuredBoot.autoCryptenroll.enable benötigt ein gesetztes `device`.";
        }
      ];

      # Lanzaboote ersetzt systemd-boot als Bootloader-Install-Hook auf der ESP.
      boot.loader.systemd-boot.enable = lib.mkForce false;

      boot.lanzaboote = {
        enable = true;
        inherit (cfg) pkiBundle;
        # systemd-pcrlock unterstützt maximal 4 Boot-Generationen auf der ESP (PCR-4-Variantenlimit).
        configurationLimit = lib.mkForce (if cfg.measuredBoot.enable then 4 else 15);
        measuredBoot = {
          inherit (cfg.measuredBoot) enable pcrs;
          autoCryptenroll = lib.mkIf cfg.measuredBoot.autoCryptenroll.enable {
            enable = true;
            inherit (cfg.measuredBoot.autoCryptenroll) device;
          };
        };
      };
    })
  ];
}
