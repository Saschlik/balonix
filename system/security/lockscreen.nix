# ── BalonixOS — Lock-before-Sleep & Session Lock (Level 2 Security) ─────
#
# Stellt sicher, dass der Wayland-Sperrbildschirm (hyprlock, Fallback swaylock) sowohl manuell
# (`Super+L` / `loginctl lock-session`) als auch zwingend VOR Suspend & Hibernation
# aktiv wird (Protection against Wake-from-Sleep / RAM-Zugriff).
#
# Design: Schweizer 2-Gruppen-Raster (Gesetz der Nähe, Ähnlichkeit & Prägnanz)
# — Gruppe 1: Zeit & Datum (optisches Zentrum), Gruppe 2: Benutzername &
# randlose 18px-Eingabekapsel (globaler BalonixOS-Radius), Fuß-Signet:
# offizielles kreiskonstruiertes BalonixOS-Logo in Matugen-Dual-Tone.
#
# Bewusst OHNE unerwünschten Idle-Auto-Lock während der Arbeit am Schreibtisch;
# überwacht in einem eigenen User-Service unabhängig von `niri_idle.sh` (Caffeine).

{ config, pkgs, lib, ... }:

let
  cfg = config.balonix.security.lockBeforeSleep;
  officialLogoSvg = ../../assets/logo/logo_balonix_transparent.svg;

  lockRunner = pkgs.writeShellApplication {
    name = "balonix-lock";
    runtimeInputs = with pkgs; [ awww coreutils gnused imagemagick jq librsvg procps swaylock hyprlock util-linux ];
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
      ON_WRONG="4a0e20"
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
      ON_WRONG=$(hex_val "on_error" "$ON_WRONG")
      TEXT=$(hex_val "on_surface" "$TEXT")
      MUTED=$(hex_val "on_surface_variant" "$MUTED")

      # Helligkeit von BG bestimmen (0..255), damit Wallpaper-Tinting in Dark & Light Mode passt.
      BG_R=$((16#''${BG:0:2}))
      BG_G=$((16#''${BG:2:2}))
      BG_B=$((16#''${BG:4:2}))
      BG_LUM=$(( (BG_R * 299 + BG_G * 587 + BG_B * 114) / 1000 ))
      if [ "$BG_LUM" -lt 128 ]; then
        TINT_PCT="62%"
      else
        TINT_PCT="76%"
      fi

      RUNTIME_DIR="''${XDG_RUNTIME_DIR:-/tmp}"

      # Aktives Wallpaper über awww-daemon abfragen und auf CPU hochauflösend pre-blurren + tinten.
      # Vermeidet hyprlock-OpenGL-Blur- & Screencopy-DMABUF-Bugs auf NVIDIA + Hochkant-Monitoren.
      WALLPAPER=""
      if command -v awww >/dev/null 2>&1; then
        WALLPAPER=$(awww query 2>/dev/null | sed -n 's/.*currently displaying: image: //p' | head -n 1 || true)
      fi

      LOCK_BG="$RUNTIME_DIR/balonix-lock-bg.jpg"
      LOCK_BG_KEY="$RUNTIME_DIR/balonix-lock-bg.key"
      USE_LOCK_BG=0

      if [ -n "$WALLPAPER" ] && [ -r "$WALLPAPER" ]; then
        MTIME=$(stat -c '%Y' "$WALLPAPER" 2>/dev/null || echo 0)
        WANT_KEY="$WALLPAPER|$MTIME|$BG|$TINT_PCT|v2"
        CUR_KEY=""
        [ -r "$LOCK_BG_KEY" ] && CUR_KEY=$(cat "$LOCK_BG_KEY" 2>/dev/null || true)

        if [ "$WANT_KEY" != "$CUR_KEY" ] || [ ! -r "$LOCK_BG" ]; then
          TMP_BG="$RUNTIME_DIR/balonix-lock-bg.tmp.jpg"
          if magick "$WALLPAPER" -scale '1600x>' -blur 0x18 -fill "#$BG" -colorize "$TINT_PCT" "$TMP_BG" 2>/dev/null; then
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

      # Offizielles kreiskonstruiertes BalonixOS-Logo in den aktiven Matugen-Akzentfarben rendern.
      LOCK_LOGO="$RUNTIME_DIR/balonix-lock-logo.png"
      LOCK_LOGO_KEY="$RUNTIME_DIR/balonix-lock-logo.key"
      LOGO_WANT_KEY="$ACCENT|$ACCENT2|v2"
      LOGO_CUR_KEY=""
      [ -r "$LOCK_LOGO_KEY" ] && LOGO_CUR_KEY=$(cat "$LOCK_LOGO_KEY" 2>/dev/null || true)
      USE_LOCK_LOGO=0

      if [ "$LOGO_WANT_KEY" != "$LOGO_CUR_KEY" ] || [ ! -r "$LOCK_LOGO" ]; then
        TMP_SVG="$RUNTIME_DIR/balonix-lock-logo.tmp.svg"
        TMP_PNG="$RUNTIME_DIR/balonix-lock-logo.tmp.png"
        sed -e "s/#7EBAE4/#$ACCENT/gi" -e "s/#5277C3/#$ACCENT2/gi" ${officialLogoSvg} > "$TMP_SVG"
        if rsvg-convert -w 144 -h 144 "$TMP_SVG" -o "$TMP_PNG" 2>/dev/null; then
          mv -f "$TMP_PNG" "$LOCK_LOGO"
          printf '%s' "$LOGO_WANT_KEY" > "$LOCK_LOGO_KEY"
          USE_LOCK_LOGO=1
        else
          rm -f "$TMP_PNG" 2>/dev/null || true
        fi
        rm -f "$TMP_SVG" 2>/dev/null || true
      else
        USE_LOCK_LOGO=1
      fi

      if [ "$USE_LOCK_LOGO" -eq 1 ]; then
        LOGO_BLOCK=$(cat <<LOGOEOF
      # Ruhiges Marken-Signet am unteren Bildrand (32 px Rasterabstand)
      image {
          monitor =
          path = $LOCK_LOGO
          size = 36
          rounding = 0
          border_size = 0
          position = 0, 32
          halign = center
          valign = bottom
      }
      LOGOEOF
        )
      else
        LOGO_BLOCK=""
      fi

      # Benutzername XML-sicher für die Unlock-Gruppe aufbereiten.
      RAW_USER="$(id -un)"
      SAFE_USER=$(printf '%s' "$RAW_USER" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g')

      # ── Primär: hyprlock (ext-session-lock-v1, läuft auf Niri) ───────────
      # Screencopy & FadeIn deaktiviert, weil NVIDIA-DMABUF-Screencopy auf Niri
      # sonst Streifen-Artefakte erzeugt.
      #
      # Abstandslogik in echten Pango-96-DPI-Punkten (Gesetz der Nähe: Zäsur > 4 × Innenabstand):
      #   Gruppe 1 (Zeit):   96pt (+116, Ink +163.5..+70.5) · 21.5px · 13pt (+42, Ink +49..+33)
      #   Zäsur:             91px Weißraum
      #   Gruppe 2 (Unlock): 12pt (-64, Ink -58..-71)       · 17px   · Feld (-112, 320×48, R=18)
      #   Fuß-Signet:        Logo (bottom +32, 36px)
      CONF="$RUNTIME_DIR/balonix-hyprlock.conf"
      umask 077
      cat > "$CONF" <<EOF
      general {
          hide_cursor = true
          ignore_empty_input = true
          disable_screencopy = true
          screencopy_mode = 1
      }

      animations {
          enabled = false
      }

      $BG_BLOCK

      # ── Gruppe 1: Zeit & Datum (optischer Schwerpunkt) ───────────────────
      label {
          monitor =
          text = \$TIME
          color = rgb($TEXT)
          font_size = 96
          font_family = Geist SemiBold
          shadow_passes = 0
          position = 0, 116
          halign = center
          valign = center
      }

      label {
          monitor =
          text = cmd[update:60000] date "+%A, %-d. %B"
          color = rgb($MUTED)
          font_size = 13
          font_family = Geist Medium
          shadow_passes = 0
          position = 0, 42
          halign = center
          valign = center
      }

      # ── Gruppe 2: Identität & Entsperren (globaler Radius 18px) ──────────
      label {
          monitor =
          text = $SAFE_USER
          color = rgb($TEXT)
          font_size = 12
          font_family = Geist Medium
          shadow_passes = 0
          position = 0, -64
          halign = center
          valign = center
      }

      input-field {
          monitor =
          size = 320, 48
          rounding = 18
          outline_thickness = 0
          outer_color = rgba(00000000)
          inner_color = rgba(''${SURF}e6)
          font_color = rgb($TEXT)
          check_color = rgb($ACCENT)
          fail_color = rgb($WRONG)
          capslock_color = rgb($ACCENT)
          numlock_color = rgba(''${SURF}e6)
          bothlock_color = rgb($ACCENT)
          dots_size = 0.24
          dots_spacing = 0.42
          dots_center = true
          dots_rounding = -1
          fade_on_empty = false
          hide_input = false
          font_family = Geist
          placeholder_text = <span size="11pt" foreground="##$MUTED">Passwort</span>
          fail_text = <span size="11pt" foreground="##$ON_WRONG">Falsches Passwort  (\$ATTEMPTS)</span>
          shadow_passes = 0
          position = 0, -112
          halign = center
          valign = center
      }

      $LOGO_BLOCK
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
