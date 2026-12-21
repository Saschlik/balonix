# ── BalonixOS — `balonix` & `balonix-update` Kommandozeilen-Werkzeuge ─────
#
# Eigenes Bedien-Werkzeug der Distribution (statt rohem `nixos-rebuild`).
#
#   balonix info          Version, Generation, Bauplan-Pfad, Profile
#   balonix check         Secret-Scan + nix flake check
#   balonix dev           Entwickler-Werkzeuge (check, watch, test-orchestrator, status)
#   balonix test          Check + nixos-rebuild test (aktiv bis Neustart)
#   balonix apply         nixos-rebuild switch (fragt nach Bestätigung)
#   balonix profile       Status aller System-Profile anzeigen
#   balonix update        BalonixOS sicher aktualisieren (ruft balonix-update auf)
#   balonix rollback      Zur vorherigen Generation zurück
#   balonix generations   Alle Generationen auflisten
#
# Außerdem: /etc/balonix → OS-Repo/Runtime, /etc/balonix-personal → privates Repo.

{ config, pkgs, lib, ... }:

let
  osRepo = config.balonix.personal.repoPath;
  personalRepo =
    if config.balonix.personal.personalRepoPath != null
    then config.balonix.personal.personalRepoPath
    else osRepo;
  cfgChannel = config.balonix.update.channel;
  cfgActivationMode = config.balonix.update.activationMode;
  cfgAutoSnapshot = lib.boolToString config.balonix.update.autoSnapshot;

  balonixUpdate = pkgs.writeShellApplication {
    name = "balonix-update";
    runtimeInputs = with pkgs; [ bash coreutils findutils git gnugrep gnused jq nix nixos-rebuild ];
    text = ''
      set -euo pipefail

      OS_REPO="''${BALONIX_REPO:-${osRepo}}"
      CFG_PERSONAL_REPO="${personalRepo}"
      CFG_CHANNEL="${cfgChannel}"
      DEFAULT_ACT_MODE="${cfgActivationMode}"
      AUTO_SNAPSHOT="${cfgAutoSnapshot}"

      PERSONAL_REPO="''${BALONIX_PERSONAL_REPO:-}"
      if [ -z "$PERSONAL_REPO" ]; then
        if [ -n "$CFG_PERSONAL_REPO" ] && [ -d "$CFG_PERSONAL_REPO" ]; then
          PERSONAL_REPO="$CFG_PERSONAL_REPO"
        elif [ -d "/etc/balonix-personal" ]; then
          PERSONAL_REPO="/etc/balonix-personal"
        elif [ -d "''${HOME:-/nonexistent}/balonix-personal" ]; then
          PERSONAL_REPO="''${HOME}/balonix-personal"
        else
          PERSONAL_REPO="$OS_REPO"
        fi
      fi
      [ -d "$PERSONAL_REPO" ] || PERSONAL_REPO="$OS_REPO"
      REAL_REPO=$(readlink -f "$PERSONAL_REPO" 2>/dev/null || echo "$PERSONAL_REPO")
      HOST="''${BALONIX_HOST:-desktop}"
      STATE_ROOT="''${XDG_STATE_HOME:-''${HOME:-/tmp}/.local/state}/balonix"
      SNAPSHOT_ROOT="$STATE_ROOT/snapshots"

      MODE="os"            # os | all
      ACTION="interactive" # interactive | auto | check | build | boot | test | switch | rollback | generations | gc | snapshots | restore_snapshot | channel
      JSON_OUT=false
      NO_FLATPAK=false
      NO_SNAPSHOT=false
      SUDO_CMD="sudo"
      GC_DAYS="14"
      TARGET_CHANNEL=""
      RESTORE_NAME=""

      bold()  { printf '\033[1m%s\033[0m\n' "$*"; }
      info()  { printf '\033[34m[INFO]\033[0m %s\n' "$*"; }
      ok()    { printf '\033[32m[ OK ]\033[0m %s\n' "$*"; }
      warn()  { printf '\033[33m[WARN]\033[0m %s\n' "$*"; }
      die()   { printf '\033[31m✗ %s\033[0m\n' "$*" >&2; exit 1; }

      show_help() {
        cat <<'HELPEOF'
BalonixOS Updater v2 (Transaktionales 4-Level-Update-System)

Aktualisiert BalonixOS (inputs.balonix) sauber, ohne persönliche Einstellungen
in settings/, hosts/ oder level0-secrets/ jemals zu überschreiben.

Verwendung: balonix-update [OPTIONEN]

Modi:
  --os                       Nur BalonixOS-Kern (Input 'balonix') aktualisieren (Standard)
  --all                      Alle Flake-Inputs (inkl. nixpkgs & eigene Flakes) + Flatpak
  --check [--json]           Nur prüfen, ob ein BalonixOS-Update vorliegt (keine Änderung)
  --build                    Update laden und bauen, noch nicht aktivieren
  --auto                     Smart: 'boot' bei Kernel/GPU/Niri/Systemd-Änderung, sonst 'switch'
  --boot                     Für den nächsten Neustart vormerken (empfohlen bei Kern-Updates)
  --test                     Update bauen und temporär testen (bis Neustart)
  --switch, -y, --yes        Update bauen und direkt dauerhaft aktivieren
  --channel KANAL            Release-Kanal wechseln: stable | beta | alpha
  --snapshots                Gespeicherte Vor-Update-Snapshots anzeigen
  --restore-snapshot NAME    flake.lock & settings/ aus einem Snapshot wiederherstellen
  --rollback                 Zur vorherigen Systemgeneration zurückkehren
  --generations              Alle gespeicherten Systemgenerationen auflisten
  --gc [TAGE]                Ungenutzte alte Generationen & Store-Reste entfernen (Standard: 14)

Weitere Optionen:
  --no-snapshot              Keinen automatischen User-Space-Snapshot vorab anlegen
  --no-flatpak               Bei --all keine Flatpaks aktualisieren
  --sudo-cmd PFAD            Alternativer Rechte-Wrapper (z. B. balonix-sudo)
  -h, --help                 Diese Hilfe anzeigen
HELPEOF
      }

      while [ "$#" -gt 0 ]; do
        case "$1" in
          --os) MODE="os" ;;
          --all|--packages) MODE="all" ;;
          --check) ACTION="check" ;;
          --json) JSON_OUT=true ;;
          --build) ACTION="build" ;;
          --auto) ACTION="auto" ;;
          --boot) ACTION="boot" ;;
          --test) ACTION="test" ;;
          --switch|-y|--yes) ACTION="switch" ;;
          --rollback) ACTION="rollback" ;;
          --generations) ACTION="generations" ;;
          --snapshots) ACTION="snapshots" ;;
          --restore-snapshot)
            [ "$#" -ge 2 ] || die "--restore-snapshot erwartet einen Snapshot-Namen"
            ACTION="restore_snapshot"
            RESTORE_NAME="$2"
            shift
            ;;
          --restore-snapshot=*)
            ACTION="restore_snapshot"
            RESTORE_NAME="''${1#--restore-snapshot=}"
            ;;
          --channel)
            [ "$#" -ge 2 ] || die "--channel erwartet: stable, beta oder alpha"
            ACTION="channel"
            TARGET_CHANNEL="$2"
            shift
            ;;
          --channel=*)
            ACTION="channel"
            TARGET_CHANNEL="''${1#--channel=}"
            ;;
          --gc)
            ACTION="gc"
            if [ "$#" -ge 2 ] && [[ "''${2:-}" =~ ^[0-9]+$ ]]; then
              GC_DAYS="$2"
              shift
            fi
            ;;
          --no-flatpak) NO_FLATPAK=true ;;
          --no-snapshot) NO_SNAPSHOT=true ;;
          --sudo-cmd)
            [ "$#" -ge 2 ] || die "--sudo-cmd erwartet einen Pfad"
            SUDO_CMD="$2"
            shift
            ;;
          --sudo-cmd=*)
            SUDO_CMD="''${1#--sudo-cmd=}"
            ;;
          -h|--help) show_help; exit 0 ;;
          *) die "Unbekannte Option: $1 (siehe: balonix-update --help)" ;;
        esac
        shift
      done

      elevate() {
        local action_title="$1"
        local reason_text="$2"
        shift 2
        if [ "$(id -u)" -eq 0 ]; then
          "$@"
        elif [ -n "$SUDO_CMD" ] && [ "$(basename "$SUDO_CMD")" = "balonix-sudo" ]; then
          "$SUDO_CMD" --action "$action_title" --reason "$reason_text" -- "$@"
        elif [ -n "$SUDO_CMD" ]; then
          "$SUDO_CMD" "$@"
        else
          sudo "$@"
        fi
      }

      if [ "$ACTION" = "generations" ]; then
        bold "📚 Gespeicherte Systemgenerationen"
        elevate "Generationen anzeigen" "Systemgenerationen auflisten" \
          nix-env --list-generations --profile /nix/var/nix/profiles/system
        exit 0
      fi

      if [ "$ACTION" = "rollback" ]; then
        bold "⏪ Rollback auf vorherige Systemgeneration"
        elevate "BalonixOS Rollback" "Vorherige Systemgeneration aktivieren" \
          nixos-rebuild switch --rollback
        ok "Rollback erfolgreich abgeschlossen."
        exit 0
      fi

      if [ "$ACTION" = "gc" ]; then
        [[ "$GC_DAYS" =~ ^[0-9]+$ ]] && [ "$GC_DAYS" -ge 1 ] || die "Ungültige Tageszahl für --gc: $GC_DAYS"
        bold "🧹 System bereinigen (älter als ''${GC_DAYS} Tage)"
        elevate "BalonixOS bereinigen" "Alte Generationen und Store-Reste (> ''${GC_DAYS} Tage) entfernen" \
          nix-collect-garbage --delete-older-than "''${GC_DAYS}d"
        ok "Bereinigung abgeschlossen."
        exit 0
      fi

      if [ "$ACTION" = "snapshots" ]; then
        bold "📸 Gespeicherte Vor-Update-Snapshots ($SNAPSHOT_ROOT)"
        if [ ! -d "$SNAPSHOT_ROOT" ]; then
          echo "  (noch keine Snapshots vorhanden)"
          exit 0
        fi
        mapfile -t snaps < <(find "$SNAPSHOT_ROOT" -mindepth 1 -maxdepth 1 -type d -name 'pre-*' | sort -r)
        if [ "''${#snaps[@]}" -eq 0 ]; then
          echo "  (noch keine Snapshots vorhanden)"
          exit 0
        fi
        for sdir in "''${snaps[@]}"; do
          sname=$(basename "$sdir")
          sdate="unbekannt"
          srev=""
          if [ -f "$sdir/metadata.json" ]; then
            sdate=$(jq -r '.at // "unbekannt"' "$sdir/metadata.json" 2>/dev/null || echo "unbekannt")
            srev=$(jq -r '.balonix_rev // ""' "$sdir/metadata.json" 2>/dev/null || true)
          fi
          printf "  • %-22s  %s%s\n" "$sname" "$sdate" "''${srev:+  (BalonixOS: $srev)}"
        done
        exit 0
      fi

      [ -d "$REAL_REPO" ] || die "Konfigurations-Verzeichnis nicht gefunden: $REAL_REPO"
      [ -f "$REAL_REPO/flake.nix" ] || die "Keine flake.nix in $REAL_REPO gefunden"

      if [ "$ACTION" = "restore_snapshot" ]; then
        [[ "$RESTORE_NAME" =~ ^[A-Za-z0-9._-]+$ ]] || die "Ungültiger Snapshot-Name: $RESTORE_NAME"
        snap_dir="$SNAPSHOT_ROOT/$RESTORE_NAME"
        [ -d "$snap_dir" ] || die "Snapshot nicht gefunden: $snap_dir"
        bold "⏪ Stelle Snapshot '$RESTORE_NAME' wieder her"
        if [ -f "$snap_dir/flake.lock" ]; then
          cp -f "$snap_dir/flake.lock" "$REAL_REPO/flake.lock"
          ok "flake.lock wiederhergestellt"
        fi
        if [ -d "$snap_dir/settings" ]; then
          mkdir -p "$REAL_REPO/settings"
          cp -a "$snap_dir/settings/." "$REAL_REPO/settings/"
          ok "settings/ wiederhergestellt"
        fi
        if [ -f "$snap_dir/managed-configs.json" ]; then
          mkdir -p "$STATE_ROOT"
          cp -f "$snap_dir/managed-configs.json" "$STATE_ROOT/managed-configs.json"
        fi
        info "Zum Übernehmen des Systemstands jetzt 'balonix apply' oder 'nixos-rebuild switch --flake $REAL_REPO#$HOST' ausführen."
        exit 0
      fi

      if [ "$ACTION" = "channel" ]; then
        case "$TARGET_CHANNEL" in
          stable|beta|alpha) ;;
          *) die "Ungültiger Kanal '$TARGET_CHANNEL' (erlaubt: stable, beta, alpha)" ;;
        esac
        if ! grep -qE 'github:Saschlik/balonix' "$REAL_REPO/flake.nix"; then
          die "Entwicklermodus erkannt (kein github:Saschlik/balonix in $REAL_REPO/flake.nix) — Kanalwechsel nur bei Remote-Flakes."
        fi
        sed -i -E "s|(github:Saschlik/balonix)(/[A-Za-z0-9._-]+)?|\\1/$TARGET_CHANNEL|g" "$REAL_REPO/flake.nix"
        ok "Release-Kanal in $REAL_REPO/flake.nix auf '$TARGET_CHANNEL' gesetzt."
        ACTION="check"
      fi

      has_balonix_input() {
        local lock_file="$REAL_REPO/flake.lock"
        if [ -f "$lock_file" ] && jq -e '.nodes.root.inputs.balonix // empty' "$lock_file" >/dev/null 2>&1; then
          return 0
        fi
        if grep -Eq '(^|[[:space:].])balonix[[:space:]]*=' "$REAL_REPO/flake.nix" 2>/dev/null; then
          return 0
        fi
        return 1
      }

      inspect_balonix_status() {
        local lock_file="$REAL_REPO/flake.lock"
        local node_name=""
        local mode="single-repo"
        local locked_rev=""
        local locked_last_mod=""
        local upstream_rev=""
        local update_available="null"
        local lock_age_days="null"
        local local_dirty=0
        local source_desc=""

        if [ -f "$lock_file" ]; then
          local now_ts
          now_ts=$(date +%s)
          local mtime
          mtime=$(stat -c '%Y' "$lock_file" 2>/dev/null || echo "$now_ts")
          lock_age_days=$(( (now_ts - mtime) / 86400 ))

          node_name=$(jq -r '.nodes.root.inputs.balonix // empty | if type == "array" then .[0] else . end' "$lock_file" 2>/dev/null || true)
        fi

        if [ -n "$node_name" ]; then
          local orig_type orig_owner orig_repo orig_ref orig_url
          orig_type=$(jq -r --arg n "$node_name" '.nodes[$n].original.type // empty' "$lock_file" 2>/dev/null || true)
          orig_owner=$(jq -r --arg n "$node_name" '.nodes[$n].original.owner // empty' "$lock_file" 2>/dev/null || true)
          orig_repo=$(jq -r --arg n "$node_name" '.nodes[$n].original.repo // empty' "$lock_file" 2>/dev/null || true)
          orig_ref=$(jq -r --arg n "$node_name" '.nodes[$n].original.ref // empty' "$lock_file" 2>/dev/null || true)
          orig_url=$(jq -r --arg n "$node_name" '.nodes[$n].original.url // empty' "$lock_file" 2>/dev/null || true)
          locked_rev=$(jq -r --arg n "$node_name" '.nodes[$n].locked.rev // empty' "$lock_file" 2>/dev/null || true)
          locked_last_mod=$(jq -r --arg n "$node_name" '.nodes[$n].locked.lastModified // empty' "$lock_file" 2>/dev/null || true)

          if [ "$orig_type" = "github" ] && [ -n "$orig_owner" ] && [ -n "$orig_repo" ]; then
            mode="2-layer-remote"
            source_desc="github:''${orig_owner}/''${orig_repo}''${orig_ref:+/$orig_ref}"
            local ls_ref="HEAD"
            if [ -n "$orig_ref" ]; then
              ls_ref="refs/heads/''${orig_ref}"
            fi
            upstream_rev=$(git ls-remote "https://github.com/''${orig_owner}/''${orig_repo}.git" "$ls_ref" 2>/dev/null | awk 'NR==1 {print $1}' || true)
            if [ -z "$upstream_rev" ] && [ -n "$orig_ref" ]; then
              upstream_rev=$(git ls-remote "https://github.com/''${orig_owner}/''${orig_repo}.git" "$orig_ref" 2>/dev/null | awk 'NR==1 {print $1}' || true)
            fi
          elif [ "$orig_type" = "git" ] && [[ "$orig_url" == file://* ]]; then
            mode="2-layer-dev"
            local local_os_path
            local_os_path="''${orig_url#file://}"
            local_os_path="''${local_os_path%%\?*}"
            source_desc="$local_os_path"
            if [ -d "$local_os_path/.git" ]; then
              if [ -n "$orig_ref" ] && git -C "$local_os_path" rev-parse --verify "refs/heads/$orig_ref" >/dev/null 2>&1; then
                upstream_rev=$(git -C "$local_os_path" rev-parse "refs/heads/$orig_ref" 2>/dev/null || true)
              else
                upstream_rev=$(git -C "$local_os_path" rev-parse HEAD 2>/dev/null || true)
              fi
              local_dirty=$(git -C "$local_os_path" status --porcelain 2>/dev/null | wc -l || echo 0)
            fi
          fi

          if [ -n "$locked_rev" ] && [ -n "$upstream_rev" ]; then
            if [ "$locked_rev" != "$upstream_rev" ]; then
              update_available="true"
            else
              update_available="false"
            fi
          fi
        elif [ -d "$REAL_REPO/.git" ]; then
          source_desc="$REAL_REPO"
          locked_rev=$(git -C "$REAL_REPO" rev-parse HEAD 2>/dev/null || true)
          if git -C "$REAL_REPO" rev-parse --abbrev-ref --symbolic-full-name '@{u}' >/dev/null 2>&1; then
            git -C "$REAL_REPO" fetch --quiet 2>/dev/null || true
            upstream_rev=$(git -C "$REAL_REPO" rev-parse '@{u}' 2>/dev/null || true)
            local behind_cnt
            behind_cnt=$(git -C "$REAL_REPO" rev-list --count 'HEAD..@{u}' 2>/dev/null || echo 0)
            if [ "$behind_cnt" -gt 0 ]; then
              update_available="true"
            else
              update_available="false"
            fi
          fi
        fi

        local locked_short="" upstream_short=""
        [ -n "$locked_rev" ] && locked_short="''${locked_rev:0:7}"
        [ -n "$upstream_rev" ] && upstream_short="''${upstream_rev:0:7}"

        if [ "$JSON_OUT" = true ]; then
          jq -nc \
            --arg mode "$mode" \
            --arg channel "$CFG_CHANNEL" \
            --arg repo "$REAL_REPO" \
            --arg source "$source_desc" \
            --arg locked_rev "$locked_short" \
            --arg upstream_rev "$upstream_short" \
            --argjson update_available "$update_available" \
            --argjson lock_age_days "$lock_age_days" \
            --argjson local_dirty "$local_dirty" \
            --arg locked_last_modified "''${locked_last_mod:-}" \
            '{
              mode: $mode,
              channel: $channel,
              repo: $repo,
              source: $source,
              locked_rev: (if $locked_rev == "" then null else $locked_rev end),
              upstream_rev: (if $upstream_rev == "" then null else $upstream_rev end),
              update_available: $update_available,
              lock_age_days: $lock_age_days,
              local_dirty: $local_dirty,
              locked_last_modified: (if $locked_last_modified == "" then null else ($locked_last_modified | tonumber? // null) end)
            }'
          return 0
        fi

        bold "🔍 BalonixOS Update-Prüfung"
        echo "Konfiguration:  $REAL_REPO"
        echo "Modus:          $mode''${source_desc:+ ($source_desc)}"
        echo "Kanal:          $CFG_CHANNEL"
        echo "Aktiver Stand:  ''${locked_short:-unbekannt}"
        echo "Neuester Stand: ''${upstream_short:-nicht erreichbar}"
        if [ "$lock_age_days" != "null" ]; then
          echo "Lock-Alter:    ''${lock_age_days} Tag(e)"
        fi
        if [ "$local_dirty" -gt 0 ]; then
          warn "Im lokalen BalonixOS-Repo gibt es ''${local_dirty} uncommittete Datei(en) (werden im Flake erst nach Commit berücksichtigt)."
        fi
        if [ "$update_available" = "true" ]; then
          ok "Ein BalonixOS-Update ist verfügbar! Starte 'balonix-update' zum Aktualisieren."
        elif [ "$update_available" = "false" ]; then
          ok "BalonixOS ist auf dem neuesten Stand."
        else
          warn "Online-/Upstream-Stand konnte nicht ermittelt werden."
        fi
      }

      if [ "$ACTION" = "check" ]; then
        inspect_balonix_status
        exit 0
      fi

      # ── Sicheres Update mit automatischem flake.lock Rollback ─────────────
      LOCK_FILE="$REAL_REPO/flake.lock"
      LOCK_BACKUP=""
      TMP_BUILD_DIR=""
      UPDATE_COMMITTED=false

      cleanup_on_exit() {
        local rc=$?
        if [ "$rc" -ne 0 ] && [ -n "$LOCK_BACKUP" ] && [ -f "$LOCK_BACKUP" ] && [ "$UPDATE_COMMITTED" != true ]; then
          cp -f "$LOCK_BACKUP" "$LOCK_FILE" 2>/dev/null || true
          warn "Update oder Build fehlgeschlagen — flake.lock wurde automatisch auf den vorherigen Stand zurückgesetzt."
        fi
        [ -n "$LOCK_BACKUP" ] && rm -f "$LOCK_BACKUP" 2>/dev/null || true
        [ -n "$TMP_BUILD_DIR" ] && rm -rf "$TMP_BUILD_DIR" 2>/dev/null || true
        exit "$rc"
      }
      trap cleanup_on_exit EXIT INT TERM

      read_locked_balonix_rev() {
        [ -f "$LOCK_FILE" ] || return 0
        local n
        n=$(jq -r '.nodes.root.inputs.balonix // empty | if type == "array" then .[0] else . end' "$LOCK_FILE" 2>/dev/null || true)
        if [ -n "$n" ]; then
          jq -r --arg n "$n" '.nodes[$n].locked.rev // empty' "$LOCK_FILE" 2>/dev/null || true
        fi
      }

      bold "🌌 BalonixOS Update"
      info "Konfigurations-Repo: $REAL_REPO (Host: $HOST)"
      info "Deine persönlichen Einstellungen in settings/ und hosts/ bleiben unverändert."

      # Im Entwicklermodus auf uncommittete OS-Änderungen hinweisen
      if [ -f "$LOCK_FILE" ]; then
        balonix_node=$(jq -r '.nodes.root.inputs.balonix // empty | if type == "array" then .[0] else . end' "$LOCK_FILE" 2>/dev/null || true)
        if [ -n "$balonix_node" ]; then
          orig_url=$(jq -r --arg n "$balonix_node" '.nodes[$n].original.url // empty' "$LOCK_FILE" 2>/dev/null || true)
          if [[ "$orig_url" == file://* ]]; then
            dev_os="''${orig_url#file://}"
            dev_os="''${dev_os%%\?*}"
            if [ -d "$dev_os/.git" ]; then
              dirty_os=$(git -C "$dev_os" status --porcelain 2>/dev/null | wc -l || echo 0)
              if [ "$dirty_os" -gt 0 ]; then
                warn "Entwicklermodus: $dev_os hat $dirty_os uncommittete Datei(en)."
                warn "Flake-Inputs verwenden immer den letzten committeten Git-Stand."
              fi
            fi
          fi
        fi
      fi

      BEFORE_REV=$(read_locked_balonix_rev)
      if [ -f "$LOCK_FILE" ]; then
        LOCK_BACKUP=$(mktemp /tmp/balonix-flake-lock-XXXXXX)
        cp -f "$LOCK_FILE" "$LOCK_BACKUP"
      fi

      create_pre_update_snapshot() {
        local snap_id snap_dir now_iso
        snap_id="pre-$(date +%Y%m%d-%H%M%S)"
        snap_dir="$SNAPSHOT_ROOT/$snap_id"
        now_iso=$(date -Iseconds)
        mkdir -p "$snap_dir"
        if [ -f "$LOCK_FILE" ]; then
          cp -f "$LOCK_FILE" "$snap_dir/flake.lock"
        fi
        if [ -d "$REAL_REPO/settings" ]; then
          cp -a "$REAL_REPO/settings" "$snap_dir/settings"
        fi
        if [ -f "$STATE_ROOT/managed-configs.json" ]; then
          cp -f "$STATE_ROOT/managed-configs.json" "$snap_dir/managed-configs.json"
        fi
        jq -nc \
          --arg id "$snap_id" \
          --arg at "$now_iso" \
          --arg balonix_rev "''${BEFORE_REV:0:7}" \
          --arg repo "$REAL_REPO" \
          '{id: $id, at: $at, balonix_rev: $balonix_rev, repo: $repo}' > "$snap_dir/metadata.json"

        local -a snap_dirs=()
        mapfile -t snap_dirs < <(find "$SNAPSHOT_ROOT" -mindepth 1 -maxdepth 1 -type d -name 'pre-*' | sort -r)
        if [ "''${#snap_dirs[@]}" -gt 10 ]; then
          local old_snap
          for old_snap in "''${snap_dirs[@]:10}"; do
            rm -rf "$old_snap"
          done
        fi
        ok "User-Space-Snapshot angelegt: $snap_id"
      }

      if [ "$AUTO_SNAPSHOT" = "true" ] && [ "$NO_SNAPSHOT" != true ]; then
        create_pre_update_snapshot
      fi

      if [ "$MODE" = "os" ] && has_balonix_input; then
        info "Aktualisiere ausschließlich BalonixOS-Kern (Input 'balonix')…"
        nix --extra-experimental-features "nix-command flakes" flake update balonix --flake "$REAL_REPO"
      else
        info "Aktualisiere alle Flake-Inputs (BalonixOS, nixpkgs & weitere Flakes)…"
        nix --extra-experimental-features "nix-command flakes" flake update --flake "$REAL_REPO"
      fi

      AFTER_REV=$(read_locked_balonix_rev)
      if [ -n "$BEFORE_REV" ] && [ -n "$AFTER_REV" ]; then
        if [ "$BEFORE_REV" != "$AFTER_REV" ]; then
          ok "BalonixOS Revision aktualisiert: ''${BEFORE_REV:0:7} → ''${AFTER_REV:0:7}"
        else
          info "BalonixOS Revision unverändert: ''${AFTER_REV:0:7}"
        fi
      fi

      if [ "$MODE" = "all" ] && [ "$NO_FLATPAK" != true ] && command -v flatpak >/dev/null 2>&1; then
        info "Aktualisiere installierte Flatpak-Apps…"
        flatpak update -y || warn "Flatpak-Update meldete einen Hinweis (System-Build läuft weiter)."
      fi

      TMP_BUILD_DIR=$(mktemp -d /tmp/balonix-build-XXXXXX)
      info "Prüfe und baue neue Systemgeneration (noch ohne Aktivierung)…"
      (
        cd "$TMP_BUILD_DIR"
        nixos-rebuild build --flake "$REAL_REPO#$HOST"
      )
      ok "Neuer System-Build erfolgreich geprüft!"

      # Ab hier ist der Build valide; Lockfile nicht mehr zurückrollen
      UPDATE_COMMITTED=true

      needs_staged_boot() {
        local new_sys="$1"
        [ -d "$new_sys" ] && [ -d /run/current-system ] || return 1
        local sub cur new
        for sub in kernel initrd kernel-modules systemd sw/bin/niri; do
          cur=$(readlink -f "/run/current-system/$sub" 2>/dev/null || true)
          new=$(readlink -f "$new_sys/$sub" 2>/dev/null || true)
          if [ -n "$cur" ] && [ -n "$new" ] && [ "$cur" != "$new" ]; then
            return 0
          fi
        done
        return 1
      }

      activate_boot() {
        info "Markiere neue BalonixOS-Generation sicher für den nächsten Neustart (nixos-rebuild boot)…"
        elevate "BalonixOS Staged Update" "Geprüfte BalonixOS-Generation für nächsten Neustart vormerken" \
          nixos-rebuild boot --flake "$REAL_REPO#$HOST"
        ok "BalonixOS-Update ist vorgemerkt und wird beim nächsten Neustart automatisch aktiv."
      }

      if [ "$ACTION" = "build" ]; then
        info "Build liegt bereit. Zum Aktivieren später 'balonix apply' ausführen."
        exit 0
      fi

      if [ "$ACTION" = "boot" ]; then
        activate_boot
        exit 0
      fi

      if [ "$ACTION" = "test" ]; then
        info "Aktiviere Update testweise (gilt bis zum nächsten Neustart)…"
        elevate "BalonixOS Test-Aktivierung" "Neues BalonixOS-Update temporär testen" \
          nixos-rebuild test --flake "$REAL_REPO#$HOST"
        ok "Test-Aktivierung erfolgreich!"
        exit 0
      fi

      if [ "$ACTION" = "switch" ]; then
        info "Aktiviere neue BalonixOS-Generation dauerhaft…"
        elevate "BalonixOS aktualisieren" "Geprüfte BalonixOS-Generation dauerhaft aktivieren" \
          nixos-rebuild switch --flake "$REAL_REPO#$HOST"
        ok "BalonixOS erfolgreich aktualisiert und aktiviert!"
        exit 0
      fi

      if [ "$ACTION" = "auto" ]; then
        if needs_staged_boot "$TMP_BUILD_DIR/result"; then
          warn "Kern-Änderung erkannt (Kernel, Grafik, Systemd oder Niri) — verwende sicheren Staged Boot."
          activate_boot
        else
          info "Reines User-Space-/App-Update — schalte direkt um (switch)…"
          elevate "BalonixOS aktualisieren" "Geprüfte BalonixOS-Generation dauerhaft aktivieren" \
            nixos-rebuild switch --flake "$REAL_REPO#$HOST"
          ok "BalonixOS erfolgreich aktualisiert und aktiviert!"
        fi
        exit 0
      fi

      # Interaktiver Standardmodus
      if [ -t 0 ]; then
        if needs_staged_boot "$TMP_BUILD_DIR/result" || [ "$DEFAULT_ACT_MODE" = "boot" ]; then
          warn "Kern-Änderung erkannt (Kernel, Grafik, Systemd oder Niri)."
          read -r -p "Aktivierung: [B]eim nächsten Neustart (empfohlen) / [S]ofort umschalten / [A]bbrechen [B/s/a] " ans
          case "''${ans:-B}" in
            s|S)
              elevate "BalonixOS aktualisieren" "Geprüfte BalonixOS-Generation dauerhaft aktivieren" \
                nixos-rebuild switch --flake "$REAL_REPO#$HOST"
              ok "BalonixOS erfolgreich aktualisiert und aktiviert!"
              ;;
            a|A|n|N)
              info "Build ist bereit und verifiziert. Aktivieren jederzeit mit 'balonix apply'."
              ;;
            *)
              activate_boot
              ;;
          esac
        else
          read -r -p "Neue BalonixOS-Generation jetzt dauerhaft aktivieren (switch)? [j/N] " ans
          case "$ans" in
            j|J|y|Y|ja|JA)
              elevate "BalonixOS aktualisieren" "Geprüfte BalonixOS-Generation dauerhaft aktivieren" \
                nixos-rebuild switch --flake "$REAL_REPO#$HOST"
              ok "BalonixOS erfolgreich aktualisiert und aktiviert!"
              ;;
            *)
              info "Build ist bereit und verifiziert. Aktivieren jederzeit mit 'balonix apply'."
              ;;
          esac
        fi
      else
        info "Nicht-interaktive Sitzung: Build verifiziert (--auto, --boot oder --switch zum Aktivieren)."
      fi
    '';
  };

  balonix = pkgs.writeShellApplication {
    name = "balonix";
    runtimeInputs = with pkgs; [ git nix nixos-rebuild coreutils gnugrep jq ];
    text = ''
      OS_REPO="''${BALONIX_REPO:-${osRepo}}"
      REPO="''${BALONIX_PERSONAL_REPO:-${personalRepo}}"
      [ -d "$REPO" ] || REPO="$OS_REPO"
      HOST="''${BALONIX_HOST:-desktop}"
      FLAKE="$REPO#$HOST"

      bold() { printf '\033[1m%s\033[0m\n' "$*"; }
      die()  { printf '\033[31m✗ %s\033[0m\n' "$*" >&2; exit 1; }

      [ -d "$REPO" ] || die "Bauplan nicht gefunden: $REPO"

      do_check() {
        bold "🔍 Secret-Scan"
        scan="$OS_REPO/.agents/plugins/balonixos/scripts/secret_scan.sh"
        if [ -x "$scan" ]; then "$scan" || die "Secret-Scan fehlgeschlagen"; else echo "(übersprungen – Skript fehlt)"; fi
        bold "🧪 nix flake check"
        nix flake check "$REPO" || die "flake check fehlgeschlagen"
      }

      case "''${1:-info}" in
        info)
          # shellcheck disable=SC1091
          . /etc/os-release
          host_file="$REPO/hosts/$HOST/default.nix"
          active_profiles=""
          for p in base desktop; do
            if grep -Eq "^[[:space:]]*[^#].*(profiles/''${p}\.nix|nixosModules\.''${p}([[:space:]];]|$))" "$host_file" 2>/dev/null; then
              active_profiles="''${active_profiles}''${p} "
            fi
          done
          active_profiles="''${active_profiles% }"

          balonix_rev=""
          if [ -f "$REPO/flake.lock" ]; then
            node_name=$(jq -r '.nodes.root.inputs.balonix // empty | if type == "array" then .[0] else . end' "$REPO/flake.lock" 2>/dev/null || true)
            if [ -n "$node_name" ]; then
              balonix_rev=$(jq -r --arg n "$node_name" '.nodes[$n].locked.rev // empty' "$REPO/flake.lock" 2>/dev/null || true)
            fi
          fi

          git_state="nicht als Git-Repo initialisiert"
          if [ -d "$REPO/.git" ]; then
            git_state=$(git -C "$REPO" log -1 --format='%h %s' 2>/dev/null || echo "Git-Historie leer")
          fi

          bold "$PRETTY_NAME"
          echo "Basis:       ''${ID_LIKE:-nixos}"
          echo "Generation:  $(readlink /nix/var/nix/profiles/system | grep -o '[0-9]\+')"
          echo "Bauplan:     $REPO ($HOST)"
          if [ -n "$balonix_rev" ]; then
            echo "BalonixOS:   ''${balonix_rev:0:7} (gesperrt in flake.lock)"
          fi
          echo "Profile:     ''${active_profiles:-keine erkannt}"
          echo "Git-Stand:   $git_state"
          ;;
        profile|profiles)
          bold "📦 BalonixOS Profile ($HOST)"
          echo ""
          host_file="$REPO/hosts/$HOST/default.nix"
          for p in base desktop; do
            if grep -Eq "^[[:space:]]*[^#].*(profiles/''${p}\.nix|nixosModules\.''${p}([[:space:]];]|$))" "$host_file" 2>/dev/null; then
              printf "  \033[32m●\033[0m %-12s \033[2m(aktiv)\033[0m\n" "$p"
            else
              printf "  \033[37m○\033[0m %-12s \033[2m(inaktiv)\033[0m\n" "$p"
            fi
          done
          echo ""
          echo "Tipp: Profile werden deklarativ in $host_file verwaltet."
          ;;
        check)    do_check ;;
        dev)
          sub="''${2:-help}"
          case "$sub" in
            check)
              "$OS_REPO/scripts/dev/dev-check.sh" "''${@:3}"
              ;;
            watch)
              "$OS_REPO/scripts/dev/dev-watch.sh"
              ;;
            test-orchestrator)
              bold "🦀 Rust Orchestrator Tests"
              if command -v cargo >/dev/null 2>&1; then
                cargo test --manifest-path "$OS_REPO/system/llm-agent/orchestrator/Cargo.toml"
              else
                nix develop "$OS_REPO" --command cargo test --manifest-path "$OS_REPO/system/llm-agent/orchestrator/Cargo.toml"
              fi
              ;;
            status)
              bold "🛠️  BalonixOS Entwickler-Status"
              echo "OS-Repo:       $OS_REPO"
              echo "Personal-Repo: $REPO"
              echo "Branch:        $(git -C "$OS_REPO" branch --show-current 2>/dev/null || echo '?')"
              echo "Letzter Stand: $(git -C "$OS_REPO" log -1 --format='%h %s' 2>/dev/null || echo '?')"
              echo "Änderungen:    $(git -C "$OS_REPO" status --porcelain 2>/dev/null | wc -l) Datei(en)"
              echo "Orchestrator:  $(if [ -f "$OS_REPO/system/llm-agent/orchestrator/target/debug/balonixos-orchestrator" ]; then echo "Kompiliert (Debug)"; else echo "Nicht gebaut"; fi)"
              ;;
            *)
              bold "🛠️  BalonixOS Entwickler-Befehle (balonix dev):"
              echo "  balonix dev check              → Schneller Pre-Flight-Check (<3s)"
              echo "  balonix dev watch              → Live UI Watcher (AGS/Astal and Niri)"
              echo "  balonix dev test-orchestrator  → Rust Orchestrator Unit-Tests"
              echo "  balonix dev status             → Aktueller Entwicklungs- & Git-Status"
              ;;
          esac
          ;;
        test)     do_check; bold "🚀 Test-Aktivierung"; sudo nixos-rebuild test --flake "$FLAKE" ;;
        apply)
          read -r -p "Dauerhaft aktivieren (switch)? [j/N] " a
          [ "$a" = "j" ] || [ "$a" = "J" ] || die "Abgebrochen"
          sudo nixos-rebuild switch --flake "$FLAKE" ;;
        update)   shift; exec "${balonixUpdate}/bin/balonix-update" "$@" ;;
        rollback) sudo nixos-rebuild switch --rollback ;;
        generations) sudo nix-env --list-generations --profile /nix/var/nix/profiles/system ;;
        -h|--help|help)
          sed -n '5,14p' "${./balonix-cli.nix}" | sed 's/^# \{0,1\}//' ;;
        *) die "Unbekannter Befehl: $1 (siehe: balonix help)" ;;
      esac
    '';
  };
in
{
  environment.systemPackages = [ balonix balonixUpdate ];
}
