# ── BalonixOS Capability Recipe: Video Editing & Color Grading ─────────────
# Vollständiger Videoschnitt- & Postproduktions-Stack:
# Kdenlive, verlustfreier Videoschnitt, Transcoding & Hardware-Beschleunigung.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.recipes.videoProduction;
in
{
  options.balonix.recipes.videoProduction = {
    enable = lib.mkEnableOption "Video Editing & Color Grading Production Stack";
  };

  config = lib.mkIf cfg.enable {
    # ── 1. Videoschnitt-Werkzeuge ─────────────────────────────────────────
    environment.systemPackages = with pkgs; [
      kdePackages.kdenlive         # Multitrack Video Editor
      losslesscut-bin              # Ultraschneller verlustfreier Videoschnitt
      handbrake                    # Video Transcoder & Batch Processing
      mediainfo                    # Audio/Video Metadaten Inspektion
      ffmpeg-full                  # Umfassende Codecs & Filter
      frei0r                       # Video-Effekt-Plugins für Kdenlive
    ];

    # ── 2. Hardware Video-Dekodierung & Beschleunigung ───────────────────
    hardware.graphics = {
      enable = true;
      extraPackages = with pkgs; [
        intel-media-driver
        intel-vaapi-driver
        libva-vdpau-driver
        libvdpau-va-gl
      ];
    };
  };
}
