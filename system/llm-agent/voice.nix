# ── BalonixOS — Balo Voice Subsystem (STT & TTS, Level 2) ───────────────
#
# 100 % lokal, EU-/FOSS-konform, 0 MB VRAM im Standby:
#   - STT: `whisper-cpp` / `whisper-cpp-vulkan` (MIT, Finish-to-Standby)
#   - TTS: `piper-tts` (MIT, ONNX CPU < 150 ms, 0 MB VRAM) + Thorsten-Voice (CC0/MIT)
#   - Steuerung: `balonix-voice` (Alias `balonix-dictate` -> `balonix-voice dictate`)

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.voice;
  whisperPkg = if cfg.stt.vulkan then pkgs.whisper-cpp-vulkan else pkgs.whisper-cpp;
in
{
  options.balonix.voice = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Aktiviert Balo Voice (lokale Spracheingabe & Sprachausgabe ohne Cloud-Zwang).";
    };

    stt = {
      vulkan = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = "Nutzt `whisper-cpp-vulkan` für schnelle GPU-Transkription mit sofortigem Finish-to-Standby (0 MB VRAM danach).";
      };
    };

    tts = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = "Installiert `piper-tts` (MIT, ONNX CPU) und `espeak-ng` für natürliche lokale Sprachausgabe.";
      };
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = with pkgs; [
      whisperPkg
      wtype
      wl-clipboard
      playerctl
      (writeShellScriptBin "balonix-voice" ''
        exec balonixos-orchestrator voice "$@"
      '')
      (writeShellScriptBin "balonix-dictate" ''
        exec balonix-voice dictate "$@"
      '')
    ] ++ lib.optionals cfg.tts.enable [
      pkgs.piper-tts
      pkgs.espeak-ng
    ];
  };
}
