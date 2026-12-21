# ── BalonixOS — Encrypted Hibernation & ZRAM-First Isolation (Level 1) ──
#
# Konfiguriert sicheres Suspend-to-Disk (Hibernation) über LUKS-verschlüsselten Swap,
# ohne die ZRAM-Laufzeitleistung im Alltag durch NVMe-Auslagerung zu beeinträchtigen.
#
# Funktionsweise ("Hibernate-Only / ZRAM-First"):
#   - `zramSwap.priority` wird auf 100 angehoben (hoch).
#   - Der persistente LUKS-Swap aus `swapDevices` behält Standardpriorität (`null` → -2).
#   - Im normalen Betrieb nutzt Linux ausschließlich komprimiertes ZRAM; erst wenn
#     `systemctl hibernate` läuft, landet das Speicherabbild verschlüsselt auf NVMe.

{ config, lib, ... }:

let
  cfg = config.balonix.platform.hibernation;

  # Ermittelt automatisch das erste blockbasierte Swap-Gerät des Hosts, sofern kein
  # expliziter Pfad (z. B. Btrfs-Swapfile) angegeben wurde.
  detectedSwapDevice =
    let
      blockSwaps = builtins.filter (s: (s.device or "") != "") config.swapDevices;
    in
    if blockSwaps == [ ] then "" else (builtins.head blockSwaps).device;

  resolvedResumeDevice =
    if cfg.resumeDevice != null then cfg.resumeDevice else detectedSwapDevice;
in
{
  options.balonix.platform.hibernation = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Aktiviert Suspend-to-Disk (Hibernation) über das konfigurierte (verschlüsselte)
        Swap-Gerät. ZRAM behält im Alltag durch hohe Priorität Vorrang.
      '';
    };

    resumeDevice = lib.mkOption {
      type = lib.types.nullOr lib.types.str;
      default = null;
      description = ''
        Absoluter Gerätepfad für `resume=` im Kernel (z. B. `/dev/mapper/luks-...`).
        Bei `null` wird automatisch das erste definierte Gerät aus `swapDevices` verwendet.
      '';
    };

    resumeOffset = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.unsigned;
      default = null;
      description = "Optionaler Btrfs-Swapfile-Offset (`resume_offset=`) falls kein eigener Swap-Block genutzt wird.";
    };

    zramPriority = lib.mkOption {
      type = lib.types.ints.between 1 32767;
      default = 100;
      description = "Priorität für ZRAM gegenüber dem persistenten Hibernation-Swap (Standard: 100 vs. -2).";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = resolvedResumeDevice != "";
        message = "balonix.platform.hibernation.enable ist aktiv, aber weder `resumeDevice` noch `swapDevices` sind definiert.";
      }
      {
        assertion = lib.hasPrefix "/" resolvedResumeDevice;
        message = "balonix.platform.hibernation.resumeDevice muss ein absoluter Pfad sein: ${resolvedResumeDevice}";
      }
    ];

    boot.resumeDevice = lib.mkDefault resolvedResumeDevice;
    boot.kernelParams =
      (lib.optionals (cfg.resumeOffset != null) [
        "resume_offset=${toString cfg.resumeOffset}"
      ])
      ++ (lib.optionals (config.balonix.hardware.nvidia.enable or false) [
        # NVIDIA-VRAM-Sicherung auf persistentes /var/tmp schreiben statt ins RAM-basierte /tmp
        "nvidia.NVreg_TemporaryFilePath=/var/tmp"
      ]);

    # ZRAM immer streng vor persistentem Disk-Swap bevorzugen (0 B NVMe-Auslagerung im Normalbetrieb).
    zramSwap.priority = lib.mkDefault cfg.zramPriority;
  };
}
