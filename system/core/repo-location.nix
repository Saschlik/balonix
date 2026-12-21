# ── BalonixOS — Systemweiter Ort der Baupläne ────────────────────────────
#
# Ziel-Layout:
#   Entwickler-Modus (falls ~/balonixOS vorhanden):
#     ~/balonixOS           ← schreibbares Basis-OS-Repo
#     ~/balonix-personal    ← optionales privates Konfigurations-Repo
#     /etc/balonix          → Symlink auf ~/balonixOS
#   Endnutzer-Modus (2-Schichten-Flake ohne lokales ~/balonixOS):
#     ~/.local/share/balonix/runtime ← schreibbarer Runtime-Baum (state/ + configs/)
#                                      mit Read-Only-Links in den aktiven /nix/store
#     ~/balonix-personal    ← persönliches Konfigurations-Repo (Host, Secrets, Settings)
#     /etc/balonix          → Symlink auf ~/.local/share/balonix/runtime
#   Gemeinsam:
#     /etc/balonix-personal → Symlink auf ~/balonix-personal (falls vorhanden)
#     /etc/nixos            → Symlink auf /etc/balonix-personal (oder /etc/balonix)

{ config, pkgs, lib, inputs ? {}, ... }:

let
  user         = config.balonix.username;
  homeRepo     = "/home/${user}/balonixOS";
  personalHome = "/home/${user}/balonix-personal";
  runtimeDir   = "/home/${user}/.local/share/balonix/runtime";
  target       = "/etc/balonix";
  personalLink = "/etc/balonix-personal";
  usePersonal  = config.balonix.personal.personalRepoPath != null;
  osSrc =
    if inputs ? balonix then inputs.balonix.outPath
    else if inputs ? self then inputs.self.outPath
    else toString ../..;

  repoLocationScript = ''
    (
      set -u
      log() { echo "balonix-repo-location: $*"; }

      # Falls /home ein eigener Mountpoint (z. B. btrfs @home) und im frühen Stage-2-Boot
      # noch nicht gemountet ist, auf den systemd-Service nach local-fs.target warten.
      if [ -f /etc/fstab ] \
        && ${pkgs.gnugrep}/bin/grep -qE '^[^#][^[:space:]]+[[:space:]]+/home([[:space:]]|$)' /etc/fstab \
        && ! ${pkgs.util-linux}/bin/mountpoint -q /home; then
        log "/home noch nicht gemountet — verschiebe auf systemd (local-fs.target)"
        exit 0
      fi

        # Wenn /etc/balonix ein physischer Ordner ist, sichern / durch Symlink ersetzen
        if [ -d "${target}" ] && [ ! -L "${target}" ]; then
          log "${target} ist Verzeichnis — ersetze durch Symlink"
          rm -rf "${target}.backup" 2>/dev/null || true
          mv "${target}" "${target}.backup"
        fi

        if [ -d "${homeRepo}/.git" ] || [ -d "${homeRepo}" ]; then
          # Entwickler-Modus: /etc/balonix -> ~/balonixOS
          ln -sfn "${homeRepo}" "${target}"

          # Niri-User-Konfigs (input, keybinds, monitors, user-overrides) auf aktiven settings/-Ordner verlinken
          settings_dir="${homeRepo}/settings"
          if [ -d "${personalHome}/settings" ]; then
            settings_dir="${personalHome}/settings"
          fi
          niri_src="${homeRepo}/configs/niri/source"
          if [ -d "$niri_src" ]; then
            for kdl in input.kdl keybinds.kdl monitors.kdl; do
              if [ -f "$settings_dir/$kdl" ]; then
                ln -sfn "$settings_dir/$kdl" "$niri_src/$kdl"
              elif [ -f "${homeRepo}/config-templates/$kdl.example" ] && [ ! -e "$niri_src/$kdl" ]; then
                ln -sfn "../../../config-templates/$kdl.example" "$niri_src/$kdl"
              fi
            done
            if [ -d "$settings_dir" ]; then
              if [ ! -d "$settings_dir/overrides" ]; then
                mkdir -p "$settings_dir/overrides"
                chown "${user}:users" "$settings_dir/overrides" 2>/dev/null || true
              fi
              if [ ! -f "$settings_dir/overrides/niri.kdl" ] && [ -f "${homeRepo}/config-templates/user-overrides.kdl.example" ]; then
                cp -f "${homeRepo}/config-templates/user-overrides.kdl.example" "$settings_dir/overrides/niri.kdl"
                chmod 0644 "$settings_dir/overrides/niri.kdl"
                chown "${user}:users" "$settings_dir/overrides/niri.kdl" 2>/dev/null || true
              fi
            fi
            if [ -f "$settings_dir/overrides/niri.kdl" ]; then
              ln -sfn "$settings_dir/overrides/niri.kdl" "$niri_src/user-overrides.kdl"
            elif [ -f "${homeRepo}/config-templates/user-overrides.kdl.example" ]; then
              ln -sfn "../../../config-templates/user-overrides.kdl.example" "$niri_src/user-overrides.kdl"
            fi
          fi
        elif [ -d "/home/${user}" ]; then
          # Endnutzer-Modus: schreibbarer Runtime-Baum mit Links in den aktiven OS-Store
          os_src="${osSrc}"
          runtime="${runtimeDir}"

          for rel_parent in ".local" ".local/share" ".local/share/balonix"; do
            if [ ! -d "/home/${user}/$rel_parent" ]; then
              mkdir -p "/home/${user}/$rel_parent"
              chown "${user}:users" "/home/${user}/$rel_parent"
            fi
          done

          # Echte schreibbare Verzeichnisse (F-46 & ADR-0008: state/ darf kein Symlink sein)
          mkdir -p \
            "$runtime/state/generated" \
            "$runtime/state/rebuild" \
            "$runtime/configs/matugen/generated" \
            "$runtime/configs/niri/source"

          if [ ! -f "$runtime/state/generated/niri.kdl" ]; then
            touch "$runtime/state/generated/niri.kdl"
          fi

          # Schreibgeschützte OS-Komponenten aus /nix/store verlinken
          for entry in scripts system experience profiles platform config-templates assets talents.d flake.nix flake.lock .agents; do
            if [ -e "$os_src/$entry" ]; then
              if [ -d "$runtime/$entry" ] && [ ! -L "$runtime/$entry" ]; then
                rm -rf "$runtime/$entry"
              fi
              ln -sfn "$os_src/$entry" "$runtime/$entry"
            fi
          done

          # Configs: statische OS-Ordner verlinken; matugen, niri, clickclick & font.conf getrennt zusammensetzen
          if [ -d "$os_src/configs" ]; then
            for cfg in "$os_src/configs/"*; do
              [ -e "$cfg" ] || continue
              base=$(basename "$cfg")
              case "$base" in
                matugen|niri|clickclick|font.conf) continue ;;
              esac
              if [ -d "$runtime/configs/$base" ] && [ ! -L "$runtime/configs/$base" ]; then
                rm -rf "$runtime/configs/$base"
              fi
              ln -sfn "$cfg" "$runtime/configs/$base"
            done
          fi

          # Schreibbare System-Schriftart-Datei (font.conf) seeden ohne Nutzer-Wahl zu überschreiben
          if [ -L "$runtime/configs/font.conf" ]; then
            rm -f "$runtime/configs/font.conf"
          fi
          if [ ! -f "$runtime/configs/font.conf" ] && [ -f "$os_src/configs/font.conf" ]; then
            cp -f "$os_src/configs/font.conf" "$runtime/configs/font.conf"
            chmod 0644 "$runtime/configs/font.conf"
          fi

          # ClickClick: Sound-Assets (presets, events, mouse.wav) aus Store, Nutzer-Status lokal schreibbar
          if [ -L "$runtime/configs/clickclick" ]; then
            rm -f "$runtime/configs/clickclick"
          fi
          mkdir -p "$runtime/configs/clickclick"
          if [ -d "$os_src/configs/clickclick" ]; then
            for cc_ro in presets events mouse.wav; do
              if [ -e "$os_src/configs/clickclick/$cc_ro" ]; then
                ln -sfn "$os_src/configs/clickclick/$cc_ro" "$runtime/configs/clickclick/$cc_ro"
              fi
            done
            for cc_rw in active_preset.txt enabled.txt enable_events.txt enable_mice.txt sink_mode.txt volume.txt; do
              if [ ! -e "$runtime/configs/clickclick/$cc_rw" ] && [ -f "$os_src/configs/clickclick/$cc_rw" ]; then
                cp -f "$os_src/configs/clickclick/$cc_rw" "$runtime/configs/clickclick/$cc_rw"
                chmod 0644 "$runtime/configs/clickclick/$cc_rw"
              fi
            done
            if [ ! -L "$runtime/configs/clickclick/active" ] && [ ! -e "$runtime/configs/clickclick/active" ]; then
              cc_active=$(readlink "$os_src/configs/clickclick/active" 2>/dev/null || echo "presets/balonix_cream")
              ln -sfn "$cc_active" "$runtime/configs/clickclick/active"
            fi
          fi

          # Matugen: Templates/Config aus Store, generated/ bleibt lokal schreibbar
          for m_item in config.toml templates; do
            if [ -e "$os_src/configs/matugen/$m_item" ]; then
              ln -sfn "$os_src/configs/matugen/$m_item" "$runtime/configs/matugen/$m_item"
            fi
          done

          # Niri: config.kdl als echte Datei, damit relative Includes (../../state/generated/niri.kdl) greifen
          if [ -f "$os_src/configs/niri/config.kdl" ]; then
            rm -f "$runtime/configs/niri/config.kdl"
            cp -f "$os_src/configs/niri/config.kdl" "$runtime/configs/niri/config.kdl"
            chmod 0644 "$runtime/configs/niri/config.kdl"
          fi

          if [ -d "$os_src/configs/niri/source" ]; then
            for n_item in "$os_src/configs/niri/source/"*; do
              [ -e "$n_item" ] || continue
              n_base=$(basename "$n_item")
              case "$n_base" in
                input.kdl|keybinds.kdl|monitors.kdl|user-overrides.kdl) continue ;;
              esac
              ln -sfn "$n_item" "$runtime/configs/niri/source/$n_base"
            done
          fi

          for kdl in input.kdl keybinds.kdl monitors.kdl; do
            if [ -f "${personalHome}/settings/$kdl" ]; then
              ln -sfn "${personalHome}/settings/$kdl" "$runtime/configs/niri/source/$kdl"
            elif [ -f "$os_src/config-templates/$kdl.example" ]; then
              ln -sfn "$os_src/config-templates/$kdl.example" "$runtime/configs/niri/source/$kdl"
            fi
          done
          if [ -d "${personalHome}/settings" ]; then
            if [ ! -d "${personalHome}/settings/overrides" ]; then
              mkdir -p "${personalHome}/settings/overrides"
              chown "${user}:users" "${personalHome}/settings/overrides" 2>/dev/null || true
            fi
            if [ ! -f "${personalHome}/settings/overrides/niri.kdl" ] && [ -f "$os_src/config-templates/user-overrides.kdl.example" ]; then
              cp -f "$os_src/config-templates/user-overrides.kdl.example" "${personalHome}/settings/overrides/niri.kdl"
              chmod 0644 "${personalHome}/settings/overrides/niri.kdl"
              chown "${user}:users" "${personalHome}/settings/overrides/niri.kdl" 2>/dev/null || true
            fi
          fi
          if [ -f "${personalHome}/settings/overrides/niri.kdl" ]; then
            ln -sfn "${personalHome}/settings/overrides/niri.kdl" "$runtime/configs/niri/source/user-overrides.kdl"
          elif [ -f "$os_src/config-templates/user-overrides.kdl.example" ]; then
            ln -sfn "$os_src/config-templates/user-overrides.kdl.example" "$runtime/configs/niri/source/user-overrides.kdl"
          fi

          chown -hR "${user}:users" "$runtime" 2>/dev/null || chown -R "${user}:users" "$runtime" || true
          ln -sfn "$runtime" "${target}"
        fi

        # /etc/balonix-personal -> ~/balonix-personal (falls vorhanden)
        if [ -d "${personalHome}" ]; then
          ln -sfn "${personalHome}" "${personalLink}"
        fi

        # /etc/nixos -> privates Repo (falls aktiv oder vorhanden), sonst OS-Repo
        nixos_target="${target}"
        if ( ${if usePersonal then "true" else "false"} || [ -e "${personalLink}" ] ) && [ -e "${personalLink}" ]; then
          nixos_target="${personalLink}"
        fi

        if [ -L /etc/nixos ]; then
          ln -sfn "$nixos_target" /etc/nixos
        elif [ ! -e /etc/nixos ]; then
          ln -s "$nixos_target" /etc/nixos
        elif [ -d /etc/nixos ] && [ -z "$(ls -A /etc/nixos)" ]; then
          rmdir /etc/nixos && ln -s "$nixos_target" /etc/nixos
        fi
      ) || true
  '';
in
{
  system.activationScripts.balonix-repo-location = {
    deps = [ "users" "groups" ];
    text = repoLocationScript;
  };

  systemd.services.balonix-repo-location = {
    description = "BalonixOS Repo- & Runtime-Symlinks (nach local-fs.target)";
    after = [ "local-fs.target" ];
    wantedBy = [ "multi-user.target" ];
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
    };
    script = repoLocationScript;
  };
}
