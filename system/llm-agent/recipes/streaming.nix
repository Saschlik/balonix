# ── BalonixOS Capability Recipe: Streaming & OBS Workstation ──────────────
# Vollständiger OBS Studio Stack mit Wayland-Plugins, Hardware-Encodern & Codecs.
# Verhindert Codec-Probleme und garantiert optimale PipeWire/Vulkan-Integration.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.recipes.streaming;
in
{
  options.balonix.recipes.streaming = {
    enable = lib.mkEnableOption "OBS Studio & Complete Multimedia Streaming Stack";
  };

  config = lib.mkIf cfg.enable {
    # ── 1. OBS Studio mit kuratierten Wayland- & Audio-Plugins ───────────
    programs.obs-studio = {
      enable = true;
      plugins = with pkgs.obs-studio-plugins; [
        obs-vaapi                  # Hardwarebeschleunigtes VA-API Encoding/Decoding
        obs-vkcapture              # Vulkan / OpenGL Direct Capture für flüssiges Game-Recording
        obs-pipewire-audio-capture # Direktes PipeWire Stream-Routing ohne Latenz
        obs-gstreamer              # GStreamer Pipeline Integration
        wlrobs                     # Wayland wlroots Screen Capture
        obs-backgroundremoval      # Lokale KI-Hintergrundentfernung (Open Source)
      ];
    };

    # ── 2. Vollständige Codec- & Multimedia-Bibliotheken ──────────────────
    environment.systemPackages = with pkgs; [
      ffmpeg-full                  # FFmpeg mit allen Audio-/Video-Codecs (NVENC, AV1, x264, x265, AAC, Opus)
      gst_all_1.gstreamer          # GStreamer Core
      gst_all_1.gst-plugins-base   # Basis-Plugins (Vorbis, Theora, ALSA, etc.)
      gst_all_1.gst-plugins-good   # Hochwertige freie Codecs & Container
      gst_all_1.gst-plugins-bad    # Erweiterte Formate & experimentelle Codecs
      gst_all_1.gst-plugins-ugly   # Proprietäre/Lizenz-beschränkte Codecs (MP3, H.264/H.265)
      gst_all_1.gst-libav          # FFmpeg/Libav Bridge für GStreamer
      gst_all_1.gst-vaapi          # Hardwarebeschleunigung für GStreamer Pipelines
      libvdpau-va-gl               # VDPAU-zu-VA-API Driver Wrapper
      vulkan-tools                 # Vulkan Diagnose für vkcapture
    ];

    # ── 3. Hardwarebeschleunigung & Grafik-Treiber-Extra-Pakete ───────────
    hardware.graphics = {
      enable = true;
      extraPackages = with pkgs; [
        nvidia-vaapi-driver
        libva-vdpau-driver
        libvdpau-va-gl
      ];
    };
  };
}
