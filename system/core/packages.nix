{ config, pkgs, lib, inputs, ... }:

{
  # Unfree Packages erlauben
  nixpkgs.config.allowUnfree = true;
  nixpkgs.config.nvidia.acceptLicense = true;

  # Einheitliche Vulkan-Only-Quelle für llama.cpp (x86_64 & aarch64, kein CUDA/ROCm).
  nixpkgs.overlays = [
    (_final: prev: {
      llama-cpp = prev.llama-cpp.override {
        vulkanSupport = true;
      };
    })
  ];

  # Firefox (Generic Browser)
  programs.firefox.enable = true;

  # AppImage Integration (Direct double-click execution via binfmt_misc & appimage-run)
  programs.appimage = {
    enable = true;
    binfmt = true;
  };

  # OpenRGB Hardware-Service (Optional option-driven)
  services.hardware.openrgb.enable = config.balonix.hardware.openrgb.enable;

  # Enable GVFS (GNOME Virtual File System)
  services.gvfs.enable = true;

  # 1. CORE SYSTEM PACKAGES (Absolutely minimal, non-GUI, terminal basics)
  environment.systemPackages = with pkgs; [
    # Monitoring & Performance
    htop
    btop
    fastfetch
    sysbench

    # Terminals & Shell Utilities
    ghostty
    yazi
    nano
    neovim
    git
    gh
    wget
    curl
    zip
    unzip
    p7zip
    jq
    fd
    fzf
    poppler-utils
    pciutils
    usbutils

    # System Control & Utils
    llama-cpp              # Bare-metal local LLM runtime (Vulkan-Only via overlay, x86_64 & ARM64)
    dysk                   # Disk analyzer
    imagemagick            # Image processing (thumbnails, wallpaper blur)
    waycorner              # Wayland hot-corner daemon (fullscreen-exit via top-left corner)
    songrec                # Audio recognition
    libnotify              # Provides notify-send
    ffmpeg                 # Audio processing
    alsa-utils             # ALSA utilities (including alsamixer)
    
    # External Storage & Network Filesystems
    exfat                  # exFAT filesystem utilities (SD cards & modern USB drives)
    ntfs3g                 # NTFS read/write support for Windows-formatted hard drives
    dosfstools             # FAT32 filesystem utilities
    cifs-utils             # SMB/CIFS network share utilities (NAS & Studio shares)
    
    # Core Libraries / Interpreter
    (python3.withPackages (ps: with ps; [
      pyyaml
      pygobject3
    ]))
  ];

  # Workaround for Puppeteer/Chrome DevTools MCP on NixOS (nutzt FOSS pkgs.chromium)
  systemd.tmpfiles.rules = [
    "d /opt/google/chrome 0755 root root -"
    "L+ /opt/google/chrome/chrome - - - - ${pkgs.chromium}/bin/chromium"
  ];

  # Dynamische Benutzererstellung und optionale Profil-Paketgruppen
  users.users."${config.balonix.username}" = {
    isNormalUser = true;
    description = config.balonix.userFullName;
    extraGroups = [
      "networkmanager"
      "wheel"
      "adbusers"
      "i2c"
      "video"
      "input"
      "kvm"
    ];
    packages = with pkgs; [
      # Standard User Packages (Always installed)
    ] ++ config.balonix.personal.packages
      ++ (lib.optionals config.balonix.hardware.openrgb.enable [
      openrgb-with-all-plugins
    ]);
  };
}
