# ── BalonixOS Capability Recipe: Vector & Graphic Design Workstation ────────
# Vollständiger Creative Design Stack für Mediengestalter:
# Farbmanagement (ICC), Schriften-Bundles, Vektor- & Raster-Grafik-Tools.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.recipes.design;
in
{
  options.balonix.recipes.design = {
    enable = lib.mkEnableOption "Graphic Design & Typography Creative Stack";
  };

  config = lib.mkIf cfg.enable {
    # ── 1. Kreativ-Werkzeuge für Grafik, Vektor & Illustration ──────────
    environment.systemPackages = with pkgs; [
      inkscape                     # Vektorgrafik (SVG) Editor
      gimp                         # Rastergrafik & Bildbearbeitung
      krita                        # Digital Painting & Illustration
      imagemagick                  # Bildmanipulation & CLI Konvertierung
      oxipng                       # Verlustfreie PNG-Optimierung
      libwebp                      # WebP-Tools (cwebp, dwebp)
      font-manager                 # Visuelle Schriftartenverwaltung
      color-picker                 # Wayland-kompatibler Pipetten-Farbwähler
      exiftool                     # Metadaten-Inspektion
    ];

    # ── 2. Professionelle Typografie & Design-Fonts ──────────────────────
    fonts.packages = with pkgs; [
      inter                        # Modernste UI-Schriftart
      jetbrains-mono               # Monospace für Code & Configs
      roboto
      roboto-mono
      noto-fonts
      noto-fonts-cjk-sans
      noto-fonts-emoji
      font-awesome
      material-symbols             # Material Design 3 Symbole
    ];

    # ── 3. Farbmanagement & ICC Profile ──────────────────────────────────
    services.colord.enable = true; # Linux Farbmanagement-Dienst
  };
}
