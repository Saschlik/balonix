# ── BalonixOS — Konfiguration übernehmen (Polkit, ADR-0012) ─────────────────
#
# Die Einstellungs-App läuft als Benutzer (Level 3, niemals root). Änderungen
# mit Takt `generation` brauchen aber eine neue Systemgeneration. Dafür gibt es
# genau EINEN erlaubten Vorgang:
#
#     systemctl start balonix-rebuild.service
#
# Das sind drei Teile, die nur zusammen funktionieren:
#
#   1. Ein Anmelde-Agent — ohne ihn erscheint der Passwort-Dialog nie, und die
#      Anfrage scheitert still mit "Interactive authentication required".
#   2. Ein Dienst, der genau `nixos-rebuild switch` ausführt und danach die
#      Warteschlange nach `state/rebuild/applied.json` überträgt.
#   3. Eine Polkit-Regel, die ausschließlich diesen Dienst und ausschließlich
#      `start` erlaubt — kein `pkexec`, kein `sudo`, kein Generalschlüssel.
#
# Die Regel ist die Prüfstelle: Wer mehr will, muss sie ändern (und das ist
# sichtbar), nicht die App.
{ config, pkgs, lib, ... }:

let
  targetUser = config.balonix.username;
  osRepo = config.balonix.personal.repoPath;
  buildRepo =
    if config.balonix.personal.personalRepoPath != null
    then config.balonix.personal.personalRepoPath
    else osRepo;

  rebuild = pkgs.writeShellApplication {
    name = "balonix-rebuild";
    runtimeInputs = [ pkgs.nixos-rebuild pkgs.git pkgs.python3 pkgs.coreutils pkgs.util-linux ];
    text = ''
      set -euo pipefail
      TARGET_USER="${targetUser}"
      OS_REPO="${osRepo}"
      OS_REAL=$(readlink -f "$OS_REPO")
      BUILD_REPO="${buildRepo}"
      if [ ! -d "$BUILD_REPO" ]; then
        BUILD_REPO="$OS_REPO"
      fi
      BUILD_REAL=$(readlink -f "$BUILD_REPO")
      STATE_DIR="$OS_REAL/state/rebuild"
      QUEUE="$STATE_DIR/queue.json"
      APPLIED="$STATE_DIR/applied.json"
      GIT_LOCK="$STATE_DIR/git.lock"

      # F-46: Root-Schutz gegen Symlink-Angriffe im Benutzerbaum (prüft state/, state/rebuild/ und Locks)
      if [ -L "$OS_REAL/state" ] || [ -L "$STATE_DIR" ] || [ -L "$QUEUE" ] || [ -L "$APPLIED" ] || [ -L "$GIT_LOCK" ]; then
        echo "🛑 SICHERHEITSFEHLER: Unerlaubter Symlink in '$OS_REAL/state' oder '$STATE_DIR' entdeckt! Abbruch." >&2
        exit 1
      fi
      if [ "$(id -u)" -eq 0 ] && id "$TARGET_USER" >/dev/null 2>&1; then
        runuser -u "$TARGET_USER" -- mkdir -p "$STATE_DIR"
        runuser -u "$TARGET_USER" -- touch "$GIT_LOCK"
      else
        mkdir -p "$STATE_DIR"
        touch "$GIT_LOCK"
      fi

      # F-40: Diff-Schranke für Level 0 Secrets & Level 1 Platform vor dem Rebuild
      ALLOW_PLATFORM=0
      if [ -f "$STATE_DIR/allow_platform_rebuild" ]; then
        rm -f "$STATE_DIR/allow_platform_rebuild"
        ALLOW_PLATFORM=1
      fi

      # Git-Operationen niemals direkt als root auf einem User-Repo ausführen
      # (sonst wird .git/index mit root:root überschrieben -> Permission denied).
      run_git() {
        local repo_dir="$1"
        shift
        local repo_uid repo_user
        repo_uid=$(stat -c '%u' "$repo_dir/.git" 2>/dev/null || echo "0")
        if [ "$(id -u)" -eq 0 ] && [ "$repo_uid" != "0" ]; then
          repo_user=$(stat -c '%U' "$repo_dir/.git" 2>/dev/null || true)
          if [ -z "$repo_user" ] || [ "$repo_user" = "UNKNOWN" ]; then
            repo_user="$TARGET_USER"
          fi
          if id "$repo_user" >/dev/null 2>&1; then
            runuser -u "$repo_user" -- git -C "$repo_dir" -c core.fsmonitor=false "$@"
            return
          fi
        fi
        git -C "$repo_dir" -c safe.directory="$repo_dir" -c core.fsmonitor=false "$@"
      }

      check_protected_tree() {
        local repo_dir="$1"
        shift
        [ -d "$repo_dir/.git" ] || return 0
        local masks untracked
        masks=$(run_git "$repo_dir" ls-files -v "$@" 2>/dev/null | grep '^[hsS] ' | cut -d' ' -f2- || true)
        if [ -n "$masks" ]; then
          local -a mask_arr=()
          mapfile -t mask_arr <<< "$masks"
          if [ "''${#mask_arr[@]}" -gt 0 ]; then
            run_git "$repo_dir" update-index --no-assume-unchanged -- "''${mask_arr[@]}" 2>/dev/null || true
            run_git "$repo_dir" update-index --no-skip-worktree -- "''${mask_arr[@]}" 2>/dev/null || true
          fi
        fi
        untracked=$(run_git "$repo_dir" ls-files --others "$@" 2>/dev/null | grep -v '\.tmp_balonix_' || true)
        if ! run_git "$repo_dir" diff-index --quiet HEAD -- "$@" 2>/dev/null || [ -n "$untracked" ]; then
          if [ "$ALLOW_PLATFORM" != "1" ]; then
            echo "🛑 SICHERHEITS-SCHRANKE (Level 0/1 Boundary) in '$repo_dir':" >&2
            echo "Unbestätigte Änderungen in '$*' festgestellt! Root-Build verweigert." >&2
            echo "Plattform- oder Secret-Änderungen erfordern explizite Bestätigung (touch state/rebuild/allow_platform_rebuild)." >&2
            run_git "$repo_dir" diff --stat HEAD -- "$@" >&2
            exit 1
          fi
        fi
      }

      export GIT_CONFIG_COUNT=4
      export GIT_CONFIG_KEY_0=safe.directory
      export GIT_CONFIG_VALUE_0="$OS_REPO"
      export GIT_CONFIG_KEY_1=safe.directory
      export GIT_CONFIG_VALUE_1="$OS_REAL"
      export GIT_CONFIG_KEY_2=safe.directory
      export GIT_CONFIG_VALUE_2="$BUILD_REPO"
      export GIT_CONFIG_KEY_3=safe.directory
      export GIT_CONFIG_VALUE_3="$BUILD_REAL"

      exec 9<>"$GIT_LOCK"
      flock -w 30 9
      check_protected_tree "$OS_REAL" platform/
      check_protected_tree "$BUILD_REAL" level0-secrets/
      flock -u 9
      exec 9>&-

      echo "── Build und Wechsel: $BUILD_REAL#desktop"
      nixos-rebuild switch --flake "$BUILD_REAL#desktop"

      # Erst nach erfolgreichem Wechsel: die Warteschlange ist übernommen.
      gen=$(readlink -f /run/current-system)
      PY_CMD=(python3)
      if [ "$(id -u)" -eq 0 ] && id "$TARGET_USER" >/dev/null 2>&1; then
        PY_CMD=(runuser -u "$TARGET_USER" -- python3)
      fi
      "''${PY_CMD[@]}" - "$QUEUE" "$APPLIED" "$gen" <<'PY'
      import datetime, json, os, sys

      queue, applied, gen = sys.argv[1], sys.argv[2], sys.argv[3]
      items = []
      try:
          with open(queue, encoding="utf-8") as fh:
              items = json.load(fh).get("items") or []
      except (OSError, ValueError):
          pass
      stamp = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
      os.makedirs(os.path.dirname(applied), exist_ok=True)
      with open(applied, "w", encoding="utf-8") as fh:
          json.dump({"generation": gen, "at": stamp, "items": items},
                    fh, indent=2, ensure_ascii=False)
      with open(queue, "w", encoding="utf-8") as fh:
          json.dump({"items": []}, fh, indent=2)
      print(f"Übernommen: {gen} ({len(items)} Eintrag/Einträge)")
      PY
    '';
  };

  rollback = pkgs.writeShellApplication {
    name = "balonix-rollback";
    runtimeInputs = [ pkgs.nixos-rebuild pkgs.nix pkgs.coreutils ];
    text = ''
      set -euo pipefail
      echo "── BalonixOS: Rollback auf vorherige Systemgeneration"
      TARGET_GEN="''${1:-}"
      if [ -n "$TARGET_GEN" ]; then
        if ! [[ "$TARGET_GEN" =~ ^[0-9]+$ ]]; then
          echo "Fehler: Generations-ID muss eine Zahl sein: $TARGET_GEN" >&2
          exit 1
        fi
        echo "── Wechsle zu Generation $TARGET_GEN"
        /run/current-system/sw/bin/nix-env --profile /nix/var/nix/profiles/system --switch-generation "$TARGET_GEN"
      else
        echo "── Rollback auf vorherige Generation"
        /run/current-system/sw/bin/nix-env --profile /nix/var/nix/profiles/system --rollback
      fi
      /nix/var/nix/profiles/system/bin/switch-to-configuration switch
      echo "── Rollback erfolgreich abgeschlossen."
    '';
  };
in
{
  # ── 1. Anmelde-Agent ──────────────────────────────────────────────────────
  # Das Niri-Flake bringt bereits einen mit (`niri-flake-polkit.service`,
  # polkit-kde-agent, WantedBy=niri.service). Gemessen: Er registriert sich
  # korrekt ("Listener online"), stirbt aber beim Sitzungs-/Niri-Neustart an
  # SIGHUP — und systemd startet ihn dann NICHT neu, weil ein sauberer
  # Signal-Exit als Erfolg gilt. Danach gäbe es nie wieder einen Dialog.
  #
  # Deshalb KEIN zweiter Agent (zwei Agenten = zwei Dialoge), sondern der
  # vorhandene wird auf `Restart=always` gesetzt.
  systemd.user.services.niri-flake-polkit.serviceConfig = {
    # mkForce, weil das Niri-Flake hier bereits `on-failure` setzt: Ohne
    # mkForce verweigert der Modulverbund die doppelte Definition — und das
    # ist gut so, denn genau diese Stelle ist eine bewusste Entscheidung.
    Restart = lib.mkForce "always";
    # RestartSec bewusst NICHT gesetzt: Das Flake setzt 1 s, und ein zweiter
    # Wert wäre wieder ein Konflikt — 1 s ist hier gut genug.
  };

  # ── 2. Die erlaubten Vorgänge ─────────────────────────────────────────────
  systemd.services.balonix-rebuild = {
    description = "BalonixOS: Konfiguration bauen und übernehmen";
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${rebuild}/bin/balonix-rebuild";
      # Ein vollständiger Build darf lange dauern — kein Abbruch durch Timeout.
      TimeoutStartSec = "0";
      # Nachvollziehbar: jede Übernahme im Journal, mit Ausgabe.
      StandardOutput = "journal";
      StandardError = "journal";
    };
  };

  systemd.services.balonix-rollback = {
    description = "BalonixOS: Rollback auf vorherige Systemgeneration";
    serviceConfig = {
      Type = "oneshot";
      ExecStart = "${rollback}/bin/balonix-rollback";
      TimeoutStartSec = "120";
      StandardOutput = "journal";
      StandardError = "journal";
    };
  };

  # ── 3. Die Regel ──────────────────────────────────────────────────────────
  # Eng gefasst: nur diese Units, nur `start`, nur lokal und nur in einer
  # aktiven Sitzung. AUTH_ADMIN heißt: der Agent fragt nach dem Passwort.
  security.polkit.extraConfig = ''
    polkit.addRule(function (action, subject) {
      if (action.id == "org.freedesktop.systemd1.manage-units" &&
          (action.lookup("unit") == "balonix-rebuild.service" ||
           action.lookup("unit") == "balonix-rollback.service") &&
          action.lookup("verb") == "start" &&
          subject.local && subject.active) {
        return polkit.Result.AUTH_ADMIN;
      }
    });
  '';
}
