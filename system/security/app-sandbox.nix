# ── BalonixOS — Declarative GUI App Sandboxing (Bubblewrap + Portals) ────
#
# Provides `balonix-app-sandbox` and optional declarative wrapper binaries
# for everyday desktop GUI apps (viewers, browsers, messengers) without
# overriding core systemPackages or breaking Wayland/PipeWire/Portal IPC.

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.security.appSandbox;

  appSandboxBin = pkgs.writeShellScriptBin "balonix-app-sandbox" (
    builtins.readFile ../../scripts/balonix-app-sandbox
  );

  pdfViewerWrapper = pkgs.writeShellScriptBin "balonix-pdf-viewer" ''
    exec ${appSandboxBin}/bin/balonix-app-sandbox --no-net --ro-home --mask-browsers -- ${pkgs.zathura}/bin/zathura "$@"
  '';

  mkIsolatedAppWrapper = name: appCfg:
    let
      binName = if appCfg.binary != null then appCfg.binary else name;
      netFlag = lib.optionalString (!appCfg.network) "--no-net";
      roFlag = lib.optionalString appCfg.readOnlyHome "--ro-home";
      browserFlag = lib.optionalString appCfg.maskBrowsers "--mask-browsers";
      rwFlags = lib.concatMapStringsSep " " (p: "--rw ${lib.escapeShellArg p}") appCfg.extraReadWritePaths;
    in
    pkgs.writeShellScriptBin "balonix-sandboxed-${name}" ''
      exec ${appSandboxBin}/bin/balonix-app-sandbox ${netFlag} ${roFlag} ${browserFlag} ${rwFlags} -- ${appCfg.package}/bin/${binName} "$@"
    '';

  isolatedWrappers = lib.mapAttrsToList mkIsolatedAppWrapper cfg.isolatedApps;
in
{
  options.balonix.security.appSandbox = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Aktiviert deklaratives GUI-App-Sandboxing via Bubblewrap (`balonix-app-sandbox`)
        mit Maskierung von Level-0-Secrets, SSH/GnuPG-Schlüsseln und Tresor-Dateien
        bei erhaltenem Wayland-, PipeWire- und XDG-Desktop-Portal-Zugriff.
      '';
    };

    sandboxedViewers = {
      enable = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = ''
          Stellt den netzwerklosen, schreibgeschützten Dokument-Wrapper `balonix-pdf-viewer`
          bereit, ohne das Basispaket `zathura` zu überschreiben.
        '';
      };
    };

    isolatedApps = lib.mkOption {
      type = lib.types.attrsOf (lib.types.submodule {
        options = {
          package = lib.mkOption {
            type = lib.types.package;
            description = "Nix-Paket der Anwendung, die gekapselt gestartet werden soll.";
          };
          binary = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            description = "Optionaler Binärname unter `package/bin/` (Standard: Attributname).";
          };
          network = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Erlaubt Netzwerkzugriff innerhalb der Sandbox (`false` setzt `--no-net`).";
          };
          readOnlyHome = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Bindet das Benutzerverzeichnis schreibgeschützt (`--ro-home`) ein.";
          };
          maskBrowsers = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Blendet Browser-Profilverzeichnisse in dieser App-Sandbox aus.";
          };
          extraReadWritePaths = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [];
            description = "Zusätzliche sichere Pfade mit Schreibzugriff (`--rw`).";
          };
        };
      });
      default = {};
      description = ''
        Deklarative GUI-Anwendungen, für die automatisch gekapselte Start-Wrapper
        (`balonix-sandboxed-<name>`) erzeugt werden.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    environment.systemPackages = with pkgs; [
      bubblewrap
      xdg-dbus-proxy
      appSandboxBin
    ]
    ++ lib.optionals cfg.sandboxedViewers.enable [
      pdfViewerWrapper
    ]
    ++ isolatedWrappers;
  };
}
