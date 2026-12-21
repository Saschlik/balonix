# ── BalonixOS Capability Recipe: Pro Audio Studio & Spatial Sound ──────────
# Vollständiger Studio-Audio-Stack: Niedriglatenz-PipeWire, Spatial 7.1 HRTF,
# Plugin-Hosts (Carla/Ardour) und DSP-Filterketten.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.recipes.audioStudio;
in
{
  options.balonix.recipes.audioStudio = {
    enable = lib.mkEnableOption "Pro Audio Production & Spatial Sound Stack";
  };

  config = lib.mkIf cfg.enable {
    # ── 1. Audio-Workstation & DSP-Werkzeuge ─────────────────────────────
    environment.systemPackages = with pkgs; [
      ardour                       # Vollwertige Digital Audio Workstation (DAW)
      carla                        # Universeller Audio Plugin Host (VST3, LV2, CLAP)
      easyeffects                  # PipeWire DSP Studio für Audio-Effekte
      lsp-plugins                  # Linux Studio Plugins (Equalizer, Kompressor, Analyzer)
      calf                         # Klassische Audio-Effekt-Suite
      dragonfly-reverb             # Erstklassiger Hall-Algorithmus
      qjackctl                     # Visuelle Audio-Patchbay für PipeWire-JACK
      pavucontrol                  # Detaillierte Audio-Kanalsteuerung
      deepfilternet                # Lokale KI-Echtzeit-Rauschunterdrückung
    ];

    # ── 2. PipeWire Niedriglatenz & Pro-Audio Konfiguration ──────────────
    services.pipewire = {
      extraConfig.pipewire."99-pro-audio" = {
        "context.properties" = {
          "default.clock.rate" = 48000;
          "default.clock.quantum" = 128;
          "default.clock.min-quantum" = 64;
          "default.clock.max-quantum" = 1024;
        };
      };
    };

    # ── 3. Realtime Audio Privilegien für latenzfreie Wiedergabe ─────────
    security.pam.loginLimits = [
      { domain = "@audio"; item = "rtprio"; type = "-"; value = "95"; }
      { domain = "@audio"; item = "memlock"; type = "-"; value = "unlimited"; }
    ];
  };
}
