# ── BalonixOS — Lock-before-Sleep & Session Lock (Level 2 Security) ─────
#
# Stellt sicher, dass der Wayland-Sperrbildschirm (hyprlock, Fallback swaylock) sowohl manuell
# (`Super+L` / `loginctl lock-session`) als auch zwingend VOR Suspend & Hibernation
# aktiv wird (Protection against Wake-from-Sleep / RAM-Zugriff).
#
# Bewusst OHNE unerwünschten Idle-Auto-Lock während der Arbeit am Schreibtisch;
# überwacht in einem eigenen User-Service unabhängig von `niri_idle.sh` (Caffeine).

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.security.lockBeforeSleep;

  # Wandelt das dual-tone Balonix-ASCII-Logo (configs/fastfetch/balonix_ascii.txt)
  # in Pango-Markup für hyprlock um (`$1` -> ACCENT, `$2` -> ACCENT2).
  asciiLines = lib.filter (l: l != "") (lib.splitString "\n" (builtins.readFile ../../configs/fastfetch/balonix_ascii.txt));
  asciiMarkupBody = lib.concatMapStringsSep "\\n" (line:
    let
      parts = builtins.split "(\\$1|\\$2)" line;
      renderPart = p:
        if builtins.isList p then
          (if builtins.head p == "$1" then "</span><span foreground=\"##__ACCENT__\">"
           else "</span><span foreground=\"##__ACCENT2__\">")
        else p;
    in
    lib.concatStrings (map renderPart parts)
  ) asciiLines;
  asciiTemplate = "<span font_desc=\"Geist Mono 7.5\" line_height=\"0.86\" foreground=\"##__ACCENT__\">${asciiMarkupBody}</span>";

  # Ruhige, layout-stabile ASCII-Telemetriewelle im Stil von ScrambleText.ts (startMatrixGhostStream).
  lockRibbon = pkgs.writeShellApplication {
    name = "balonix-lock-ribbon";
    runtimeInputs = with pkgs; [ coreutils gawk ];
    text = ''
      ACCENT="''${1:-89b4fa}"
      MUTED="''${2:-a6adc8}"
      MS=$(date +%s%3N)

      awk -v ms="$MS" -v accent="#$ACCENT" -v muted="#$MUTED" '
      BEGIN {
        pool = "0123456789ABCDEF·:──·:"
        plen = length(pool)
        n = 28
        step = int(ms / 160)
        head = (step % n) + 1
        out = ""
        in_acc = 0

        for (i = 1; i <= n; i++) {
          if (i % 6 == 0) {
            ch = " "
          } else {
            dist = i - head
            if (dist < 0) dist = -dist
            # Sanfte deterministische Welle ohne unruhiges Flimmern
            phase = (dist <= 2) ? step : int((step + i * 3) / 9)
            idx = ((phase * 37 + i * 13 + i * i * 7) % plen) + 1
            ch = substr(pool, idx, 1)
          }

          if (ch == "&") ch = "&amp;"
          else if (ch == "<") ch = "&lt;"
          else if (ch == ">") ch = "&gt;"

          d = i - head
          if (d < 0) d = -d
          is_hot = (d <= 2)

          if (is_hot && !in_acc) {
            if (i > 1) out = out "</span>"
            out = out "<span foreground=\"" accent "\">"
            in_acc = 1
          } else if (!is_hot && in_acc) {
            out = out "</span><span foreground=\"" muted "\" alpha=\"68%\">"
            in_acc = 0
          } else if (i == 1 && !is_hot) {
            out = out "<span foreground=\"" muted "\" alpha=\"68%\">"
          }
          out = out ch
        }
        out = out "</span>"
        cursor = ((step % 8) < 5) ? "▌" : " "
        printf "<span font_desc=\"Geist Mono 10.5\">%s <span foreground=\"%s\">%s</span></span>\n", out, accent, cursor
      }'
    '';
  };

  lockRunner = pkgs.writeShellApplication {
    name = "balonix-lock";
    runtimeInputs = with pkgs; [ awww coreutils gnused imagemagick jq procps swaylock hyprlock util-linux lockRibbon ];
    text = ''
      if [ -z "''${WAYLAND_DISPLAY:-}" ]; then
        echo "balonix-lock: WAYLAND_DISPLAY ist nicht gesetzt; Sperrung übersprungen." >&2
        exit 1
      fi

      LOCK_GUARD="''${XDG_RUNTIME_DIR:-/tmp}/balonix-lock.guard"
      exec 9>"$LOCK_GUARD"
      if ! flock -n 9; then
        exit 0
      fi

      # Doppelstart innerhalb derselben Benutzersitzung verhindern.
      if pgrep -u "$(id -u)" -x hyprlock >/dev/null 2>&1 \
        || pgrep -u "$(id -u)" -x swaylock >/dev/null 2>&1; then
        exit 0
      fi

      # Matugen-Palette (User-Config zuerst, dann konfiguriertes OS-Repo, sonst Fallback).
      PALETTE=""
      for candidate in \
        "''${XDG_CONFIG_HOME:-$HOME/.config}/matugen/generated/astal-colors.json" \
        "${config.balonix.personal.repoPath}/configs/matugen/generated/astal-colors.json" \
        "$HOME/balonixOS/configs/matugen/generated/astal-colors.json"; do
        if [ -r "$candidate" ]; then
          PALETTE="$candidate"
          break
        fi
      done

      BG="11111b"
      SURF="1e1e2e"
      ACCENT="89b4fa"
      ACCENT2="94e2d5"
      WRONG="f38ba8"
      TEXT="cdd6f4"
      MUTED="a6adc8"

      # Liefert immer genau 6 Hex-Ziffern (ohne #, ohne Alpha) oder den Fallback.
      hex_val() {
        local key="$1"
        local fallback="$2"
        if [ -n "$PALETTE" ]; then
          local parsed
          parsed=$(jq -r --arg k "$key" '.[$k] // empty' "$PALETTE" 2>/dev/null | tr -d '#[:space:]' || true)
          if [[ "$parsed" =~ ^[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$ ]]; then
            printf '%s' "''${parsed:0:6}"
            return 0
          fi
        fi
        printf '%s' "$fallback"
      }

      BG=$(hex_val "background" "$BG")
      SURF=$(hex_val "surface_container_high" "$SURF")
      ACCENT=$(hex_val "primary" "$ACCENT")
      ACCENT2=$(hex_val "tertiary" "$ACCENT2")
      WRONG=$(hex_val "error" "$WRONG")
      TEXT=$(hex_val "on_surface" "$TEXT")
      MUTED=$(hex_val "on_surface_variant" "$MUTED")

      # Helligkeit von BG bestimmen (0..255), damit Wallpaper-Tinting in Dark & Light Mode passt.
      BG_R=$((16#''${BG:0:2}))
      BG_G=$((16#''${BG:2:2}))
      BG_B=$((16#''${BG:4:2}))
      BG_LUM=$(( (BG_R * 299 + BG_G * 587 + BG_B * 114) / 1000 ))
      if [ "$BG_LUM" -lt 128 ]; then
        TINT_PCT="58%"
      else
        TINT_PCT="72%"
      fi

      # Aktives Wallpaper über awww-daemon abfragen und auf CPU pre-blurren + matugen-tinten.
      # Vermeidet hyprlock-OpenGL-Blur- & Screencopy-DMABUF-Bugs auf NVIDIA + Hochkant-Monitoren.
      WALLPAPER=""
      if command -v awww >/dev/null 2>&1; then
        WALLPAPER=$(awww query 2>/dev/null | sed -n 's/.*currently displaying: image: //p' | head -n 1 || true)
      fi

      RUNTIME_DIR="''${XDG_RUNTIME_DIR:-/tmp}"
      LOCK_BG="$RUNTIME_DIR/balonix-lock-bg.jpg"
      LOCK_BG_KEY="$RUNTIME_DIR/balonix-lock-bg.key"
      USE_LOCK_BG=0

      if [ -n "$WALLPAPER" ] && [ -r "$WALLPAPER" ]; then
        MTIME=$(stat -c '%Y' "$WALLPAPER" 2>/dev/null || echo 0)
        WANT_KEY="$WALLPAPER|$MTIME|$BG|$TINT_PCT"
        CUR_KEY=""
        [ -r "$LOCK_BG_KEY" ] && CUR_KEY=$(cat "$LOCK_BG_KEY" 2>/dev/null || true)

        if [ "$WANT_KEY" != "$CUR_KEY" ] || [ ! -r "$LOCK_BG" ]; then
          TMP_BG="$RUNTIME_DIR/balonix-lock-bg.tmp.jpg"
          if magick "$WALLPAPER" -scale '720x>' -blur 0x8 -fill "#$BG" -colorize "$TINT_PCT" "$TMP_BG" 2>/dev/null; then
            mv -f "$TMP_BG" "$LOCK_BG"
            printf '%s' "$WANT_KEY" > "$LOCK_BG_KEY"
            USE_LOCK_BG=1
          else
            rm -f "$TMP_BG" 2>/dev/null || true
          fi
        else
          USE_LOCK_BG=1
        fi
      fi

      if [ "$USE_LOCK_BG" -eq 1 ]; then
        BG_BLOCK=$(cat <<BGEOF
      background {
          monitor =
          path = $LOCK_BG
          color = rgb($BG)
          blur_passes = 0
      }
      BGEOF
        )
      else
        BG_BLOCK=$(cat <<BGEOF
      background {
          monitor =
          color = rgb($BG)
      }
      BGEOF
        )
      fi
      SHADOW_PASSES=0

      ASCII_LOGO=${lib.escapeShellArg asciiTemplate}
      ASCII_LOGO="''${ASCII_LOGO//__ACCENT__/$ACCENT}"
      ASCII_LOGO="''${ASCII_LOGO//__ACCENT2__/$ACCENT2}"

      # ── Primär: hyprlock (ext-session-lock-v1, läuft auf Niri) ───────────
      # Screencopy & FadeIn deaktiviert, weil NVIDIA-DMABUF-Screencopy auf Niri
      # sonst Streifen-Artefakte erzeugt.
      CONF="$RUNTIME_DIR/balonix-hyprlock.conf"
      umask 077
      cat > "$CONF" <<EOF
      general {
          hide_cursor = true
          ignore_empty_input = true
          grace = 0
          disable_screencopy = true
          screencopy_mode = 1
      }

      animations {
          enabled = false
      }

      $BG_BLOCK

      label {
          monitor =
          text = $ASCII_LOGO
          color = rgb($ACCENT)
          font_size = 8
          font_family = Geist Mono
          text_align = center
          shadow_passes = $SHADOW_PASSES
          shadow_size = 8
          shadow_color = rgba(00000044)
          position = 0, 232
          halign = center
          valign = center
      }

      label {
          monitor =
          text = \$TIME
          color = rgb($TEXT)
          font_size = 104
          font_family = Geist
          shadow_passes = $SHADOW_PASSES
          shadow_size = 10
          shadow_color = rgba(00000055)
          position = 0, 78
          halign = center
          valign = center
      }

      label {
          monitor =
          text = cmd[update:60000] date "+%A, %-d. %B"
          color = rgb($MUTED)
          font_size = 17
          font_family = Geist
          shadow_passes = $SHADOW_PASSES
          shadow_size = 6
          shadow_color = rgba(00000044)
          position = 0, 4
          halign = center
          valign = center
      }

      label {
          monitor =
          text = cmd[update:160] ${lockRibbon}/bin/balonix-lock-ribbon "$ACCENT" "$MUTED"
          color = rgb($MUTED)
          font_size = 11
          font_family = Geist Mono
          text_align = center
          shadow_passes = $SHADOW_PASSES
          shadow_size = 6
          shadow_color = rgba(00000044)
          position = 0, -30
          halign = center
          valign = center
      }

      input-field {
          monitor =
          size = 340, 52
          rounding = -1
          outline_thickness = 0
          outer_color = rgba(00000000)
          inner_color = rgba(''${SURF}e6)
          font_color = rgb($TEXT)
          check_color = rgb($ACCENT)
          fail_color = rgb($WRONG)
          capslock_color = rgb($ACCENT)
          numlock_color = rgba(''${SURF}e6)
          bothlock_color = rgb($ACCENT)
          dots_text_format = ▪
          dots_size = 0.28
          dots_spacing = 0.36
          dots_center = true
          dots_rounding = 2
          fade_on_empty = false
          hide_input = false
          font_family = Geist
          placeholder_text = <span foreground="##$MUTED">Passwort eingeben</span>
          fail_text = <span foreground="##$WRONG">Falsches Passwort  (\$ATTEMPTS)</span>
          shadow_passes = $SHADOW_PASSES
          shadow_size = 12
          shadow_color = rgba(00000055)
          position = 0, -90
          halign = center
          valign = center
      }
      EOF

      # hyprlock blockiert bis zum Entsperren -> im Hintergrund starten.
      # FD 9 (flock-Guard) wird vererbt und bleibt bis zum Entsperren gehalten.
      hyprlock --no-fade-in --config "$CONF" &
      LOCK_PID=$!

      # Auf erfolgreichen Start warten (wichtig für before-sleep: die Sitzung
      # muss gesperrt sein, bevor das System schläft).
      for _ in $(seq 1 20); do
        if ! kill -0 "$LOCK_PID" 2>/dev/null; then
          break
        fi
        sleep 0.15
      done

      if kill -0 "$LOCK_PID" 2>/dev/null; then
        exit 0
      fi

      # ── Fallback: hyprlock ist abgestürzt/nicht startbar -> swaylock ─────
      # (Sitzung darf niemals ungesperrt bleiben.)
      echo "balonix-lock: hyprlock nicht gestartet, Fallback auf swaylock." >&2
      swaylock -f \
        --ignore-empty-password \
        --color "$BG" \
        --inside-color "$SURF" \
        --ring-color "$SURF" \
        --ring-ver-color "$ACCENT" \
        --ring-wrong-color "$WRONG" \
        --line-color "00000000" \
        --separator-color "00000000" \
        --key-hl-color "$ACCENT" \
        --text-color "$TEXT" \
        --indicator-radius 86 \
        --indicator-thickness 8
    '';
  };
in
{
  options.balonix.security.lockBeforeSleep = {
    enable = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = ''
        Sperrt die Wayland-Sitzung vor Suspend/Hibernation sowie auf `loginctl lock-session`
        über einen unabhängigen swayidle-Listener und hyprlock (Fallback: swaylock).
      '';
    };
  };

  config = lib.mkMerge [
    {
      assertions = [
        {
          assertion = !(config.balonix.platform.hibernation.enable or false) || cfg.enable;
          message = "Aus Sicherheitsgründen muss `balonix.security.lockBeforeSleep.enable` bei aktiver Hibernation aktiviert sein.";
        }
      ];
    }

    (lib.mkIf cfg.enable {
      # Erlaubt hyprlock und swaylock die Passwort-Prüfung über PAM unter NixOS.
      security.pam.services.swaylock = lib.mkDefault { };
      security.pam.services.hyprlock = lib.mkDefault { };

      environment.systemPackages = [
        pkgs.hyprlock
        pkgs.swaylock
        pkgs.swayidle
        lockRunner
      ];

      # Separater User-Dienst nur für explizites Sperren & PrepareForSleep (unabhängig vom Idle-Timer).
      systemd.user.services.balonix-lock-listener = {
        description = "BalonixOS Wayland Session Lock & Before-Sleep Guard";
        wantedBy = [ "graphical-session.target" ];
        partOf = [ "graphical-session.target" ];
        after = [ "graphical-session.target" ];
        serviceConfig = {
          ExecStart = "${pkgs.swayidle}/bin/swayidle -w lock '${lockRunner}/bin/balonix-lock' before-sleep '${lockRunner}/bin/balonix-lock'";
          Restart = "always";
          RestartSec = "2s";
        };
      };
    })
  ];
}
