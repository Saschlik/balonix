# ── BalonixOS — DroidCam / Virtual Camera (v4l2loopback) ─────────────────
#
# Lädt das v4l2loopback-Kernelmodul für DroidCam (Android-Kamera als
# Webcam) und stellt das droidcam-Paket bereit.
#
# Warum ist das nötig?
# Firefox kann direkt auf V4L2-Geräte zugreifen und findet DroidCam
# daher sofort. Vesktop (Electron) hingegen geht über den
# XDG Camera-Portal, der das Gerät nur sieht wenn v4l2loopback korrekt
# als "exclusive_caps=1" geladen wird – das ist die Voraussetzung dafür,
# dass das Gerät als echte Kamera (nicht als "dummy") erkannt wird.

{ config, pkgs, ... }:

{
  # ── Kernel-Modul: v4l2loopback ─────────────────────────────────────────
  # exclusive_caps=1  → Gerät meldet sich als exklusive Kamera (kein Dummy)
  # max_buffers=2     → Minimiert Latenz bei DroidCam
  # card_label        → Lesbarer Name im Kamera-Picker
  boot.kernelModules = [ "v4l2loopback" ];
  boot.extraModulePackages = [ config.boot.kernelPackages.v4l2loopback ];
  boot.extraModprobeConfig = ''
    options v4l2loopback exclusive_caps=1 max_buffers=2 card_label="DroidCam"
  '';

  # ── Pakete ─────────────────────────────────────────────────────────────
  environment.systemPackages = with pkgs; [
    droidcam          # DroidCam-Client (verbindet sich mit der Android-App)
    v4l-utils         # v4l2-ctl zum Debuggen (z.B. v4l2-ctl --list-devices)
  ];
}
