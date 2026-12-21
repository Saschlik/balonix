# ── BalonixOS — Launcher Service (Level 2) ──────────────────────────────
#
# pop-launcher is a Rust-based application launcher by System76 (MPL-2.0).
# It provides the search brain — the AGS/Astal UI is the face.
#
# Architecture:
#   pop-launcher (Rust) ←stdin/stdout JSON→ launcher_bridge.py → AGS/Astal
#
# pop-launcher looks for plugins in:
#   1. ~/.local/share/pop-launcher/plugins/
#   2. /etc/pop-launcher/plugins/
#   3. /usr/lib/pop-launcher/plugins/
#
# In NixOS we symlink the nix-store plugins to /etc/pop-launcher/plugins
# so pop-launcher finds them without manual user setup.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.launcher;
  
  launcherBridge = pkgs.runCommand "balonix-launcher-bridge" {} ''
    mkdir -p $out/lib/balonix-launcher $out/bin
    cp -r ${../../scripts/launcher}/* $out/lib/balonix-launcher/
    cat > $out/bin/balonix-launcher-bridge <<EOF
#!${pkgs.runtimeShell}
exec ${pkgs.python3}/bin/python3 "$out/lib/balonix-launcher/launcher_bridge.py" "\$@"
EOF
    chmod +x $out/bin/balonix-launcher-bridge
  '';
  harnessBridge = pkgs.writeShellScriptBin "balonix-harness-bridge" ''
    exec balonixos-orchestrator harness "$@"
  '';
in
{
  options.balonix.launcher = {
    enable = lib.mkEnableOption "pop-launcher service for the BalonixOS AGS/Astal launcher";
  };

  config = lib.mkIf cfg.enable {
    # ── Packages (Immutable in /nix/store) ────────────────────────────
    environment.systemPackages = [
      pkgs.pop-launcher
      launcherBridge
      harnessBridge
    ];

    # ── Plugin Discovery ──────────────────────────────────────────────
    # pop-launcher scans fixed paths. We symlink the nix-store plugins
    # to /etc/pop-launcher/plugins so they're discovered automatically.
    environment.etc."pop-launcher/plugins" = {
      source = "${pkgs.pop-launcher}/share/pop-launcher/plugins";
    };

    environment.etc."pop-launcher/scripts" = {
      source = "${pkgs.pop-launcher}/share/pop-launcher/scripts";
    };
  };
}
