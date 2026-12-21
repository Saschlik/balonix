# ── BalonixOS — Security Sandbox Module (Bubblewrap DSL & Jailing) ───────
#
# Pillar 2: Ephemeral Tool & Script Jailing
# Provides the `balonix-sandbox` (and alias `run-in-jail`) CLI utility,
# wrapping bubblewrap to execute untrusted tools in an unprivileged,
# secret-masked, read-only namespace.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.security.sandbox;
  sandboxScript = pkgs.writeShellScriptBin "balonix-sandbox" (builtins.readFile ../../scripts/balonix-sandbox);
  runInJailScript = pkgs.writeShellScriptBin "run-in-jail" ''
    exec ${sandboxScript}/bin/balonix-sandbox "$@"
  '';
in
{
  options.balonix.security.sandbox = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Enables bubblewrap sandboxing and the balonix-sandbox CLI utility.";
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = with pkgs; [
      bubblewrap
      sandboxScript
      runInJailScript
    ];
  };
}
