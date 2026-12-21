{ config, pkgs, lib, ... }:

{
  # Greetd Display Manager mit tuigreet (Konsolenbasiert, extrem stabil auf Nvidia-Hardware)
  services.greetd = {
    enable = true;
    settings = {
      default_session = {
        command = "${pkgs.tuigreet}/bin/tuigreet --time --remember --remember-user-session --user-menu --xsessions ${config.services.displayManager.sessionData.desktops}/share/xsessions --sessions ${config.services.displayManager.sessionData.desktops}/share/wayland-sessions";
        user = "greeter";
      };
    };
  };

  # Keymap (X11/Wayland base config)
  services.xserver.xkb = {
    layout = lib.mkDefault config.balonix.keyboardLayout;
    variant = lib.mkDefault config.balonix.keyboardVariant;
  };

  # Console Keymap
  console.keyMap = lib.mkDefault config.balonix.keyboardLayout;

  # Base Desktop fallback assets
  environment.systemPackages = with pkgs; [
    adwaita-icon-theme
  ];
}
