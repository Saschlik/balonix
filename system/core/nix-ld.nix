# ── BalonixOS — FHS Execution Layer (nix-ld) ─────────────────────────────
#
# Enables unpatched dynamic ELF binaries (e.g. downloaded language servers,
# precompiled Node/Python binaries, AppImages, external agent tools) to run
# seamlessly on NixOS without manual patchelf intervention.

{ config, pkgs, lib, ... }:

{
  programs.nix-ld = {
    enable = true;
    libraries = with pkgs; [
      stdenv.cc.cc.lib
      zlib
      fuse3
      icu
      openssl
      curl
      glib
      libGL
      libglvnd
      mesa
      vulkan-loader
      pipewire
      alsa-lib
      libpulseaudio
      libxkbcommon
      fontconfig
      freetype
      pango
      cairo
      gdk-pixbuf
      gtk3
      dbus
      expat
      libdrm
      libusb1
      libuuid
      libunwind
      nspr
      nss
      systemd
      libx11
      libxscrnsaver
      libxcomposite
      libxcursor
      libxdamage
      libxext
      libxfixes
      libxi
      libxrandr
      libxrender
      libxtst
      libxcb
      libxkbfile
      libxshmfence
    ];
  };
}
