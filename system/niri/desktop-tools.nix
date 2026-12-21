{ config, pkgs, lib, inputs ? { }, ... }:

let
  system = pkgs.stdenv.hostPlatform.system;
in
{
  environment.systemPackages = (with pkgs; [
    # Theming & Material You color generation
    matugen                 # Material You color generation engine
    adw-gtk3               # GTK theme required for Matugen to theme Thunar and GTK apps
    pywalfox-native        # Native messaging host utility for the Pywalfox Firefox addon
    waypaper               # Wallpaper selector GUI
    wlsunset               # Blue light filter daemon
    ddcutil                # Hardware brightness DDC control utility

    # File Manager & Thumbnailing (Creatives & Media)
    tumbler                # Image thumbnail generator service for Thunar
    ffmpegthumbnailer      # Video clip thumbnails
    webp-pixbuf-loader     # WebP image previews
    poppler                # PDF cover page thumbnails
    librsvg                # SVG vector graphic thumbnails
    hicolor-icon-theme     # Default fallback icon theme
    shared-mime-info       # Mime type information base for file managers
    file-roller            # Archive manager GUI (backend for Thunar archive plugin)
    gnome-text-editor      # GTK4 text editor for editing configs from the GUI

    # Document & Image Viewers
    loupe                  # Modern GTK4 image viewer (default in mimeapps.list)
    zathura                # Fast, keyboard-centric PDF and document viewer (default in mimeapps.list)
    font-manager           # Typography and font manager for media creation

    # Desktop System & Utility UIs
    (pkgs.callPackage ../../experience/settings {}) # Settings 2.0 (GTK4/Libadwaita, 11 Routen)
    (pkgs.callPackage ../../experience/clock {})    # Balonix Uhr (GTK4/Libadwaita: Timer, Fokus, Wecker, Stoppuhr, Weltuhr)
    (pkgs.callPackage ../../experience/onboarding {}) # BalonixOS First-Boot Onboarding (GTK4/Libadwaita)
    (writeShellScriptBin "balonix-clipboard" "exec python3 /etc/balonix/scripts/desktop_apps/balonix_clipboard.py \"$@\"")
    # `balonix-voice`, `balonix-dictate`, `whisper-cpp(-vulkan)` & `piper-tts` werden zentral über `system/llm-agent/voice.nix` bereitgestellt.
    gnome-calculator       # Modern GTK4 calculator
    baobab                 # Disk usage analyzer
    mission-center         # Beautiful modern system performance monitor
    (writeShellScriptBin "mission-center" "exec missioncenter \"$@\"")
    pwvucontrol            # Native PipeWire volume control GUI
    blueman                # Bluetooth manager GUI and daemon services
    qpwgraph               # PipeWire patchbay graph manager
    gparted                # GUI partition manager

    # Audio/Video & Multimedia Tools
    (pkgs.callPackage ../../pkgs/clickclick {})  # ClickClick keyboard/mouse sound daemon (declarative build)
    mpv                    # Premium media player for audio playback
    ffmpeg                 # Media transcoder for audio STT/TTS recording
    # easyeffects removed — not used on BalonixOS

    # OBS Studio — Streaming & Recording
    obs-studio
    obs-studio-plugins.obs-pipewire-audio-capture   # Desktop Audio via PipeWire (Wayland)
    obs-studio-plugins.obs-vkcapture                 # Vulkan/OpenGL Game Capture (Wayland)
    obs-studio-plugins.obs-websocket                 # Remote control / Stream Deck / Browser-Dock
    obs-studio-plugins.obs-vaapi                     # VAAPI Hardware Encoding (AMD/Intel)
    obs-studio-plugins.obs-backgroundremoval         # Background removal ohne Greenscreen
    obs-studio-plugins.input-overlay                 # Tastatur/Maus Input Overlay

    # DroidCam — Android phone as webcam
    droidcam
    obs-studio-plugins.droidcam-obs                  # DroidCam OBS plugin

    # Screenshot, OCR & Dialog scripts helpers
    tesseract              # OCR engine
    slurp                  # Region selection for screenshots
    cliphist               # Clipboard manager daemon & selector helper
    yad                    # GUI dialog tool for AI recorder/transcriber scripts
  ]) ++ lib.optionals (inputs ? niri-canvas) [
    inputs.niri-canvas.packages.${system}.default # Niri Canvas (visual multi-monitor layout manager)
  ] ++ lib.optionals (inputs ? nix-shelf) [
    inputs.nix-shelf.packages.${system}.default # Nix Shelf (App-Store-inspired NixOS package storefront)
  ];

  # Primary GUI File Manager with plugins
  programs.thunar = {
    enable = true;
    plugins = with pkgs; [
      thunar-archive-plugin
      thunar-volman
    ];
  };

  # Central D-Bus Thumbnail Generator Service (Thunar & file pickers)
  services.tumbler.enable = true;
}
