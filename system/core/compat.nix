# ── BalonixOS — Level-2 ABI-Stabilität & Update-Vertrag (ADR-0021) ────────
#
# Zentrale Kompatibilitätsschicht, damit BalonixOS-Updates niemals bestehende
# persönliche Flakes (`~/balonix-personal`) durch umbenannte oder veraltete
# Optionen brechen ("Never Break User Space").
#
# Richtlinie:
#   - Keine öffentliche `balonix.*`-Option darf ohne mindestens 2 Minor-Releases
#     Übergangsfrist entfernt werden.
#   - Umbenannte Optionen werden hier zentral über `lib.mkRenamedOptionModule`
#     oder `lib.mkRemovedOptionModule` eingetragen.

{ config, lib, ... }:

let
  inherit (lib) mkOption types;
in
{
  # Zentrale Liste für künftige NixOS-Options-Aliase (ABI-Garantie ≥ 2 Releases):
  # imports = [
  #   (lib.mkRenamedOptionModule [ "balonix" "alt" ] [ "balonix" "neu" ])
  # ];
  imports = [ ];

  options.balonix.update = {
    channel = mkOption {
      type = types.enum [ "stable" "beta" "alpha" ];
      default = "alpha";
      description = "Bevorzugter BalonixOS Release-Kanal (stable, beta oder alpha).";
    };

    activationMode = mkOption {
      type = types.enum [ "auto" "boot" "switch" ];
      default = "auto";
      description = ''
        Standard-Aktivierungsstrategie für `balonix-update`:
          - "auto"   → Livetausch bei User-Space-Updates; Staged Boot bei Kernel/GPU/Niri/Systemd
          - "boot"   → Neue Generation immer für den nächsten Neustart vormerken
          - "switch" → Immer direkt im laufenden Betrieb umschalten
      '';
    };

    autoSnapshot = mkOption {
      type = types.bool;
      default = true;
      description = "Erstellt vor jedem `balonix-update` automatisch einen User-Space-Snapshot (flake.lock & settings/).";
    };

    bootVerify = {
      enable = mkOption {
        type = types.bool;
        default = true;
        description = "Prüft nach dem Boot automatisch System-Generation, Kern-Dienste und /etc/balonix.";
      };
    };
  };
}
