# Änderungen übernehmen — der Weg von der Einstellung zur Generation

Die Einstellungs-App zeigt seit jeher Werte, aber sie sagt nicht, **wann** ein
Wert gilt. Das ist der Unterschied zwischen einer Liste und einer Bedienung.

## Drei Takte, nicht zwei

| Takt | Anzahl | Was passiert | Wirkt |
| --- | --- | --- | --- |
| `live` | 7 | Befehl an einen laufenden Dienst (`wpctl`, Helligkeit) | sofort |
| `session` | 69 | Datei schreiben, Dienst liest neu (`niri msg action load-config-file`) | sofort, ohne Neustart |
| `generation` | 8 | Nix-Datei ändern → Build + Wechsel | erst nach dem Wechsel |

Die Klasse hängt an der **Einstellung**, nicht an der Domäne: Die Lautstärke ist
`live`, das Aktivieren von PipeWire ist `generation` — beides liegt unter
„Audio". Deshalb gruppiert die Oberfläche innerhalb einer Seite nach Takt, nicht
die Seiten nach Takt.

## Der eine erlaubte Vorgang

Die App läuft als Benutzer (Level 3, kein root). Für `generation` (Übernehmen & Rollback) gibt es genau zwei Polkit-geschützte Systemd-Units (`system/security/rebuild.nix`):

```
systemctl start balonix-rebuild.service    →   nixos-rebuild switch --flake "$BUILD_REAL#desktop"
systemctl start balonix-rollback.service   →   balonix-rollback (nixos-rebuild switch --rollback)
```

Drei Bausteine in `system/security/rebuild.nix`:

1. **Anmelde-Agent.** Ohne ihn erscheint kein Passwort-Dialog, und die Anfrage
   scheitert mit „Interactive authentication required". Das Niri-Flake bringt
   einen mit (`niri-flake-polkit.service`, polkit-kde). Er stirbt beim
   Sitzungsneustart an SIGHUP, und systemd startet einen sauberen Signal-Exit
   **nicht** neu — deshalb `Restart = lib.mkForce "always"`. Bewusst **kein**
   zweiter Agent: zwei Agenten bedeuten zwei Dialoge.
2. **Die Dienste (`balonix-rebuild.service` & `balonix-rollback.service`):**
   - `balonix-rebuild` ermittelt `$BUILD_REAL` (`~/balonix-personal`, Fallback `$OS_REPO`), prüft Symlink-Sicherheit im Benutzerbaum (`F-46`), erzwingt einen Level-0/Level-1-Diff-Guard (`platform/` & `level0-secrets/`) unter gemeinsamem `flock` auf `state/rebuild/git.lock` und baut mit `nixos-rebuild switch --flake "$BUILD_REAL#desktop"`.
   - Danach schreibt er über `runuser -u "$TARGET_USER"` benutzereigen nach `state/rebuild/applied.json` und leert `state/rebuild/queue.json`.
   - `balonix-rollback` ermöglicht den sicheren 1-Klick-Rollback auf die vorherige Generation (bzw. per Trigger auf eine gezielte System-Generation).
3. **Die Polkit-Regel.** Nur diese beiden Units, nur `start`, nur lokal und nur in einer
   aktiven Sitzung, mit `AUTH_ADMIN` (Passwortabfrage). Kein `pkexec`, kein
   `sudo`, keine freie Kommandozeile.

## Was „wartet" heißt — und was nicht

Die App vergleicht die Änderungszeit der `~/balonix-personal/settings/modules/**/*.nix` (ADR-0013 Takt 3) sowie offener Einträge in `state/rebuild/queue.json` mit dem Zeitpunkt der letzten Übernahme (`state/rebuild/applied.json`).

- **Das ist datei-/modulgenau.** Wer zwei Werte in derselben `.nix`-Datei
  ändert und einen davon schon übernommen hat, sieht die Datei weiter als wartend.
- **Ohne aufgezeichnete Übernahme wird nichts behauptet.** Dann steht dort
  „noch nicht erfasst" statt „alle Dateien warten".

Feldgenau wäre ein `nix eval` gegen den laufenden Stand — teurer und erst die
zweite Stufe.

## Prüfen

```bash
# Regeln und Dienste im gebauten Host-System (~/balonix-personal)
SYS=$(nix eval --raw ~/balonix-personal#nixosConfigurations.desktop.config.system.build.toplevel)
grep -A7 balonix-rebuild "$SYS"/etc/polkit-1/rules.d/*.rules
grep -E "ExecStart|Type" "$SYS"/etc/systemd/system/balonix-rebuild.service "$SYS"/etc/systemd/system/balonix-rollback.service

# Agent muss sich registrieren („Listener online")
systemctl --user start niri-flake-polkit.service
journalctl --user -u niri-flake-polkit.service -n 5 --no-pager

# Backend-Sicht der App
python3 scripts/desktop_apps/settings_backend.py status | jq .rebuild
```

Der Wechsel selbst lässt sich nur mit Passwort ausführen — die Grenze verläuft
absichtlich dort.

## Offen

- **Feldgenauigkeit**: `nix eval` je Einstellung gegen den laufenden Stand.
- **Fortschritt**: Der Dienst schreibt ins Journal; die App kennt nur
  `active`/`inactive`. Ein Fortschrittsbalken braucht eine Zeile in
  `state/rebuild/progress`, die der Build selbst aktualisiert.
- **Rücknahme**: Ein abgebrochener Build hinterlässt nichts Halbes (NixOS-
  Generationen), aber die Warteschlange bleibt gefüllt — das ist richtig so und
  sollte nur erklärt werden.
