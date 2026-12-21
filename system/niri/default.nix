# ── BalonixOS — Niri Window Manager (System Level) ──────────────────────
#
# System-wide Niri installation, helper packages, and XDG portal config.
# This is the system-level Niri service — user config lives in configs/niri/.

{ config, pkgs, inputs, ... }:

let
  system = pkgs.stdenv.hostPlatform.system;

  # Upstream AGS flake: `agsFull` bundles the CLI together with every Astal
  # library (apps, tray, wireplumber, notifd, mpris, …) and libadwaita.
  agsPkg = inputs.ags.packages.${system}.agsFull;

  # Astal IO client (`astal -i <instance> request ...`) used by keybinds,
  # scripts and the theme pipeline for IPC with the Astal GJS app.
  astalIo = inputs.astal.packages.${system}.io;

  # Astal GJS bindings (`astal/gtk4`, `astal`, …) from the matching Astal
  # revision. `ags` follows our `astal` input, so both stay in sync.
  astalGjs = pkgs.callPackage (inputs.astal.outPath + "/lang/gjs") {
    inherit pkgs;
    self = inputs.astal;
  };

  balonixShell = pkgs.callPackage ../../pkgs/balonix-shell {
    ags = agsPkg;
    astal-gjs = astalGjs;
    # GIO TLS backend so libsoup can download remote MPRIS cover art
    # (Spotify et al. expose `https://` artwork URLs).
    glib-networking = pkgs.glib-networking;
    repoPath = config.balonix.personal.repoPath;
  };
in
{
  imports = [
    inputs.niri.nixosModules.niri
  ];

  nixpkgs.overlays = [
    inputs.niri.overlays.niri
    (final: prev: {
      libdisplay-info_0_2 = prev.libdisplay-info_0_3 // { version = "0.2.0"; };
    })
  ];

  programs.niri = {
    enable = true;
    package = pkgs.niri-unstable;
  };

  # ── Force Disable CSD system-wide ───────────────────────────────────
  environment.sessionVariables = {
    # XWayland und alle Toolkits müssen dasselbe Layout wie Niri benutzen.
    # Ohne diese Werte startet Xwayland mit seinem Vorgabewert `us`, während
    # Niri `de` fährt — X11-Anwendungen (Electron, Steam, ältere GTK-Apps)
    # tippen dann amerikanisch, obwohl die Sitzung deutsch ist. Nachgewiesen:
    # `_XKB_RULES_NAMES = "evdev", "pc105", "us"`.
    XKB_DEFAULT_RULES = "evdev";
    XKB_DEFAULT_MODEL = "pc105";
    XKB_DEFAULT_LAYOUT = "de";
    XKB_DEFAULT_VARIANT = "";
    XKB_DEFAULT_OPTIONS = "";
    GTK_CSD = "0";
    QT_WAYLAND_DISABLE_WINDOWDECORATION = "1";
    QT_QPA_PLATFORMTHEME = "qt6ct";
    SDL_VIDEO_DRIVER = "wayland";
    __EGL_EXTERNAL_PLATFORM_CONFIG_DIRS = "/run/opengl-driver/share/egl/egl_external_platform.d";
  };

  # ── Wayland desktop helpers ───────────────────────────────────────────
  environment.systemPackages = with pkgs; [
    agsPkg                 # AGS CLI + all Astal libraries (Level 3 shell)
    astalIo                # Astal IO IPC client (`astal`)
    balonixShell           # Declarative AGS/Astal runtime wrapper
    grim
    playerctl
    xwayland-satellite
    wl-clipboard
    wtype                  # xdotool type for wayland (balo-engine text injection)
    wlrctl                 # Wayland CLI for window management, clicks, and mouse simulation
    hyprpicker
    awww
    uwsm
    xdg-utils
    peaclock
    bluetui
    gnome-clocks
    libsForQt5.qt5ct
    qt6Packages.qt6ct
    inotify-tools
    dart-sass
  ];

  # ── XDG Desktop Portals ──────────────────────────────────────────────
  # Chrome downloads, Discord/Vesktop screensharing, file chooser
  xdg.portal = {
    enable = true;
    config = {
      common = {
        default = [ "gtk" ];
        "org.freedesktop.impl.portal.ScreenCast" = [ "gnome" ];
        "org.freedesktop.impl.portal.Screenshot" = [ "gnome" ];
        "org.freedesktop.impl.portal.Camera" = [ "gnome" ];
      };
      niri = {
        default = [ "gtk" ];
        "org.freedesktop.impl.portal.ScreenCast" = [ "gnome" ];
        "org.freedesktop.impl.portal.Screenshot" = [ "gnome" ];
        "org.freedesktop.impl.portal.Camera" = [ "gnome" ];
      };
    };
    extraPortals = [
      pkgs.xdg-desktop-portal-gnome
      pkgs.xdg-desktop-portal-gtk
    ];
  };
}
