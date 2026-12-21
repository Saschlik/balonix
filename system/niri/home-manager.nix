{ config, pkgs, lib, inputs, ... }:

{
  # Global Home Manager settings to automatically handle existing configurations
  home-manager = {
    useGlobalPkgs = true;
    useUserPackages = true;
    backupFileExtension = "hm-backup";
  };

  # Declarative user-level home-manager configuration for Niri (dynamically allocated)
  home-manager.users."${config.balonix.username}" = { config, lib, osConfig, ... }: {
    home.stateVersion = "25.11";

    # Setup modern, premium and sharp cursor theme consistently across GTK, X11, and Wayland
    home.pointerCursor = {
      enable = true;
      gtk.enable = true;
      x11.enable = true;
      name = "Bibata-Modern-Classic";
      size = 24;
      package = pkgs.bibata-cursors;
    };

    # Enable GTK theming and set the WhiteSur icon theme
    # gtk3.enable and gtk4.enable are disabled so Home Manager does not generate static
    # read-only settings.ini files, allowing BalonixOS theme_ctl and Matugen to dynamically
    # toggle dark/light mode and GTK themes without clobbering or boot activation errors.
    gtk = {
      enable = true;
      gtk3.enable = false;
      gtk4.enable = false;
      iconTheme = {
        name = "WhiteSur-dark";
        package = pkgs.whitesur-icon-theme;
      };
    };

    # Standard-MIME-Zuordnungen beim ersten Start (oder falls fehlend) schreibbar setzen.
    # Bewusst kein schreibgeschütztes `xdg.mimeApps`, damit Nutzer den Standard-Browser
    # in Balonix Settings (`Apps -> Standard-Browser`) oder direkt im Browser dauerhaft ändern können.
    # Distro-Standard für Weblinks ist Firefox (`firefox.desktop`), ohne Chrome oder Dritt-Flakes.
    home.activation.balonixSeedMimeApps = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      config_dir="''${XDG_CONFIG_HOME:-$HOME/.config}"
      mime_file="$config_dir/mimeapps.list"
      legacy_mime="$HOME/.local/share/applications/mimeapps.list"

      if [ -L "$legacy_mime" ]; then
        case "$(readlink "$legacy_mime" 2>/dev/null || true)" in
          /nix/store/*) rm -f "$legacy_mime" ;;
        esac
      fi

      mkdir -p "$config_dir"
      if [ -L "$mime_file" ]; then
        tmp_mime="$(mktemp)"
        cat "$mime_file" > "$tmp_mime" 2>/dev/null || true
        rm -f "$mime_file"
        mv "$tmp_mime" "$mime_file"
      fi

      ${pkgs.python3}/bin/python3 - "$mime_file" <<'PY'
import configparser, os, sys

mime_file = sys.argv[1]
cfg = configparser.RawConfigParser(interpolation=None)
cfg.optionxform = str
if os.path.exists(mime_file):
    cfg.read(mime_file, encoding="utf-8")

if not cfg.has_section("Default Applications"):
    cfg.add_section("Default Applications")

app_dirs = [
    os.path.join(os.path.expanduser("~"), ".local/share/applications"),
    os.path.join(os.path.expanduser("~"), ".local/share/flatpak/exports/share/applications"),
    "/var/lib/flatpak/exports/share/applications",
    os.path.join(os.path.expanduser("~"), ".nix-profile/share/applications"),
    "/run/current-system/sw/share/applications",
]

def exists_desktop(name: str) -> bool:
    return any(os.path.isfile(os.path.join(d, name)) for d in app_dirs)

defaults = {
    "x-scheme-handler/antigravity-ide": "antigravity.desktop",
    "x-scheme-handler/antigravity": "antigravity.desktop",
    "text/html": "firefox.desktop",
    "x-scheme-handler/http": "firefox.desktop",
    "x-scheme-handler/https": "firefox.desktop",
    "text/markdown": "obsidian.desktop",
    "x-scheme-handler/obsidian": "obsidian.desktop",
    "application/pdf": "org.pwmt.zathura.desktop",
    "image/png": "org.gnome.Loupe.desktop",
    "image/jpeg": "org.gnome.Loupe.desktop",
    "video/mp4": "mpv.desktop",
    "video/x-matroska": "mpv.desktop",
    "inode/directory": "thunar.desktop",
    "application/zip": "org.gnome.FileRoller.desktop",
    "application/x-7z-compressed": "org.gnome.FileRoller.desktop",
    "application/x-tar": "org.gnome.FileRoller.desktop",
    "application/gzip": "org.gnome.FileRoller.desktop",
    "application/x-compressed-tar": "org.gnome.FileRoller.desktop",
    "application/x-xz-compressed-tar": "org.gnome.FileRoller.desktop",
    "application/zstd": "org.gnome.FileRoller.desktop",
}

sec = cfg["Default Applications"]
for k, v in defaults.items():
    cur = (sec.get(k) or "").strip()
    first = cur.split(";")[0].strip() if cur else ""
    if not first or (k in ("text/html", "x-scheme-handler/http", "x-scheme-handler/https") and not exists_desktop(first)):
        sec[k] = v

with open(mime_file, "w", encoding="utf-8") as fh:
    cfg.write(fh, space_around_delimiters=False)
PY
    '';

    # Klasse-A-Konfigurationen (OS-Standard + externe Nutzer-Overrides in ~/.config/balonix/overrides)
    # Klasse-B-Konfigurationen (btop, yazi, starship.toml, fastfetch, qt5ct, qt6ct, waycorner)
    # werden per 3-Wege-SHA-256-Sync in `balonixSyncUserConfigs` schreibbar verwaltet,
    # damit eigene Anpassungen bei System-Updates niemals überschrieben werden.
    xdg.configFile = {
      "clickclick".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/clickclick";
      "niri".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/niri";
      "matugen".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/matugen";
      "ghostty".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/ghostty";
      "bash".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/bash";
      "fish/conf.d/balonix.fish".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/fish/conf.d/balonix.fish";
      "astal".source = config.lib.file.mkOutOfStoreSymlink "${osConfig.balonix.personal.repoPath}/configs/astal";
    };

    home.activation.balonixSyncUserConfigs = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
      config_dir="''${XDG_CONFIG_HOME:-$HOME/.config}"
      state_dir="''${XDG_STATE_HOME:-$HOME/.local/state}/balonix"
      os_repo="${osConfig.balonix.personal.repoPath}"
      personal_repo="${if osConfig.balonix.personal.personalRepoPath != null then osConfig.balonix.personal.personalRepoPath else "${osConfig.balonix.personal.repoPath}"}"

      mkdir -p "$config_dir/balonix" "$state_dir"

      overrides_target="$personal_repo/settings/overrides"
      if [ ! -d "$overrides_target" ] && [ -d "$personal_repo/settings" ] && [ -w "$personal_repo/settings" ]; then
        mkdir -p "$overrides_target"
      fi
      if [ -d "$overrides_target" ]; then
        ln -sfn "$overrides_target" "$config_dir/balonix/overrides"
      elif [ ! -L "$config_dir/balonix/overrides" ]; then
        mkdir -p "$config_dir/balonix/overrides"
      fi

      if [ -f "$os_repo/scripts/desktop_apps/balonix_config_sync.py" ] && [ -d "$os_repo/configs" ]; then
        ${pkgs.python3}/bin/python3 "$os_repo/scripts/desktop_apps/balonix_config_sync.py" \
          --os-configs "$os_repo/configs" \
          --target-config "$config_dir" \
          --state-file "$state_dir/managed-configs.json" || true
      fi
    '';
  };
}
