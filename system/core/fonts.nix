{ config, lib, pkgs, ... }:

let
  cfg = config.balonix.display;

  # Leitet das korrekte rgba-Subpixel-Setting aus den Display-Optionen ab.
  # Bei OLED und CRT gibt es keine physischen RGB-Subpixel-Streifen.
  rgba =
    if cfg.type == "oled" then "none"
    else if cfg.type == "crt" then "none"
    else cfg.subpixelLayout; # lcd → nutzt das konfigurierte Layout (rgb, bgr, ...)

  # LCD-Filter: "lcddefault" für LCD, bei OLED/CRT kein LCD-Filter nötig
  lcdfilter =
    if cfg.type == "lcd" then "lcddefault"
    else "none";

  # Antialias: immer true (auch OLED profitiert von Grayscale-AA)
  antialias = "true";

in
{
  fonts.packages = with pkgs; [
    # ── Geist Font Family (Primary System & UI Typography) ─────────────
    geist-font                    # Official Geist Sans & Geist Mono (Vercel)
    nerd-fonts.geist-mono         # Geist Mono with Nerd Font symbols for terminals/code

    # ── Standard, Coding & Fallback Fonts ──────────────────────────────
    terminus_font
    nerd-fonts.jetbrains-mono
    nerd-fonts.iosevka
    nerd-fonts.symbols-only       # Essential fallback icons for Waybar, Rofi, and terminal
    atkinson-hyperlegible-next    # Legibility UI font
    inter                         # Modern UI font fallback
    roboto                        # Clean sans-serif fallback
    noto-fonts                    # Universal font fallback for global multi-language texts
    noto-fonts-cjk-sans           # CJK (Chinese, Japanese, Korean) text support
    noto-fonts-color-emoji        # Complete system-wide emoji support (no more empty square boxes!)

    # ── Office & MS Metric-Compatible Fallbacks (Client Compatibility) ─
    liberation_ttf                # Metric-compatible replacements for Arial, Times, Courier
    carlito                       # Metric-compatible replacement for Calibri
    caladea                       # Metric-compatible replacement for Cambria

    # ── Icon Fonts ─────────────────────────────────────────────────────
    font-awesome                  # Icon font used extensively by status bars (Waybar)
    material-design-icons         # Material icons for system menus and popups
  ];

  fonts.fontconfig.defaultFonts = {
    sansSerif = [ "Geist" "Inter" "Noto Sans" ];
    serif = [ "Geist" "Noto Serif" ];
    monospace = [ "GeistMono Nerd Font" "Geist Mono" "JetBrainsMono Nerd Font" ];
    emoji = [ "Noto Color Emoji" ];
  };

  # Injiziert die Rendering-Konfiguration über fonts.fontconfig.confPackages —
  # das ist der korrekte NixOS-Weg. environment.etc kann /etc/fonts/conf.d/ nicht
  # beschreiben, weil NixOS dieses Verzeichnis intern über fontconfig-etc verwaltet.
  fonts.fontconfig.confPackages = [
    (pkgs.writeTextFile {
      name = "99-balonix-rendering";
      destination = "/etc/fonts/conf.d/99-balonix-rendering.conf";
      text = ''
        <?xml version="1.0"?>
        <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
        <!--
          BALONIX AUTO-GENERATED FONT RENDERING CONFIGURATION
          Display-Typ : ${cfg.type}
          Subpixel    : ${rgba}
          LCD-Filter  : ${lcdfilter}
          Hinting     : ${cfg.hinting}

          Diese Datei wird von NixOS automatisch generiert.
          Aendere sie NICHT manuell - setze stattdessen balonix.display in settings/personal.nix.
        -->
        <fontconfig>
          <match target="font">
            <edit name="antialias"  mode="assign"><bool>${antialias}</bool></edit>
            <edit name="hinting"    mode="assign"><bool>${if cfg.hinting == "hintnone" then "false" else "true"}</bool></edit>
            <edit name="hintstyle"  mode="assign"><const>${cfg.hinting}</const></edit>
            <edit name="rgba"       mode="assign"><const>${rgba}</const></edit>
            <edit name="lcdfilter"  mode="assign"><const>${lcdfilter}</const></edit>
          </match>
        </fontconfig>
      '';
    })
  ];
}
