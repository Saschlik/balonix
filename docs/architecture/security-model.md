# BalonixOS — Security Model

> *How we keep secrets safe and the agent from running wild.*

---

## Grundregeln — the laws that override everything else

These four rules are non-negotiable. They override convenience,
override "I'll do it later," and override anything else in this
document. If a change violates one of them, the change is wrong —
not the rule.

### Grundregel #0 — NixOS sieht alles, was auf der Disk liegt

> NixOS ignoriert `.gitignore` für `nixos-rebuild`. Eine Datei, die
> auf der Disk existiert (auch wenn Git sie nicht tracked), wird vom
> System gelesen und vom Build-System bewertet.

**Konsequenz:** Wir können uns nicht auf `.gitignore` verlassen, um
Secrets "wegzumachen" oder unsichtbar zu machen. Was auf der Disk
ist, ist für NixOS da.

**Was das verbietet:**
- ❌ Secrets in `~/balonixOS/secrets/` ablegen und auf `.gitignore`
  setzen, in der Hoffnung NixOS sieht sie nicht.
- ❌ Alte Klartext-Secrets "lokal irgendwo" parken und meinen, sie
  seien weg.
- ❌ Annehmen, eine "nicht getrackte" Datei sei unsichtbar.

**Beispiel warum:** Wenn `~/balonixOS/settings/secrets/foo.txt`
existiert (nicht in Git), würde `nixos-rebuild` es trotzdem lesen,
wenn ein Modul darauf referenziert. Die Datei ist real, auch wenn
Git sie nicht kennt.

### Grundregel #1 — Verschlüsseltes gehört in Git (`balonix-personal`), Klartext nirgendwo

> Verschlüsselte `.age`-Dateien sind sicher — die gehören im privaten Host-Repo
> in `~/balonix-personal/level0-secrets/agenix/` in Git (während `~/balonixOS/level0-secrets/` nur ein Platzhalter ist).
> Klartext-Secrets (Passwörter, Tokens, `.env`) gehören **nirgendwo**
> auf die Disk: nicht in Git, nicht in `~/`, nicht in `/tmp/`.

**Was das bedeutet:**
- ✅ `.age`-Dateien → committen, pushen, versionieren.
- ✅ Klartext → nur im RAM (`/run/agenix/`, Environment-Variablen
  eines laufenden Prozesses).
- ❌ Klartext-Secrets in `.gitignore`-Verzeichnisse "verstecken".

### Grundregel #2 — Löschen heißt wirklich löschen

> Eine Datei `rm`-en heißt nicht automatisch, dass sie weg ist. Sie
> ist aus dem Filesystem entfernt, aber:
> - kann noch in einem Backup-Snapshot sein (BTRFS, Timeshift)
> - kann noch in einem früheren Git-Commit sein
> - kann noch in einem `.git`-Object sein (selbst nach Filter-Branch)
> - kann noch in einem Nix-Store-Path sein (Generationen)

**Konsequenz:** Bevor wir alte Klartext-Secrets "löschen":
1. `git grep` muss leer sein
2. `git log -p` zeigt keine Klartext-Historie
3. Nix-Store-Generationen mit den alten Secrets sind abgelaufen
4. Backup-Snapshots sind aufgezeichnet (oder absichtlich gelöscht)

### Grundregel #3 — Test mit `git grep` vor jedem Commit

> Vor jedem Commit in `~/balonixOS/`:
> ```bash
> git grep -niE "(password|passwd|secret|credential|api[_-]?key|token)[[:space:]]*[=:][[:space:]]*['\"][^'\"\$]{1,}" \
>   -- ':!*.md' ':!docs/**'
> ```
> muss leer sein. Wenn nicht: Commit zurückhalten, Klartext entfernen.

**Was das prüft:** ob aus Versehen ein Klartext-Token, ein
Passwort oder eine ".env"-Datei ins Repo gerutscht ist. Die Regex
matcht *Zuweisungen und JSON/YAML Keys mit nicht-leeren String-Literalen*
(`password = "abc"` oder `"password": "abc"`), nicht Kommentare, app-id-Pattern,
Config-Optionen, leere Strings (`""`), Variablen-Referenzen
(`${VAR}`) oder Binary-Strings.

**Beispiel warum das präzise ist:**
- ❌ `open_subtitles_api_key = '<EXAMPLE_API_KEY_REDACTED>'` — wird gefunden (Treffer, falls ein echtes Literal steht)
- ❌ `"api_key": "<EXAMPLE_API_KEY_REDACTED>"` — wird gefunden (Treffer, falls ein echtes Literal steht)
- ✅ `--ignore-empty-password` — wird ignoriert (kein `=`)
- ✅ `# Place your "nordvpn-creds.txt" in...` — wird ignoriert (kein `=`)
- ✅ `local password=""` — wird ignoriert (String leer)
- ✅ `local password="${USER_INPUT}"` — wird ignoriert (Variable-Referenz, kein Literal)
- ✅ `local credentials = {'--api-key', config.open_subtitles_api_key}` — wird ignoriert (links steht `credentials`)
- ✅ VSCode-Theme `tokenColors` — wird ignoriert (links steht `tokenColors`)

**Bei Treffer:**
1. Sofort stoppen — nichts committen.
2. Klartext-Quelle identifizieren (welcher File, welche Zeile).
3. Secret zu `~/balonix-personal/level0-secrets/agenix/*.age` migrieren.
4. Code-Pfad auf `/run/agenix/` oder Environment-Variable umstellen.
5. Erst dann: `git grep` nochmal, dann commit.

---

## Core Principles

1. **Defense in depth.** Multiple independent layers must fail before
   something bad happens. TPM2 + LUKS for disk, agenix for secrets,
   Rust validator for the agent, Nix evaluation for the final system
   state.
2. **Least privilege.** Every component runs with the minimum rights
   it needs. The Local Agent runs as your *user*, not as root.
3. **No plaintext secrets, anywhere on disk.** Ever.
4. **No "I trust the AI."** The agent is treated as a *potential
   adversary*: it can hallucinate, get prompt-injected, or be wrong.
   The system is built so a wrong or malicious agent can do minimal
   damage.
5. **Audit trail.** Every agent action is logged. We can always
   answer "what did the system do and why."

## Secret Handling

### Storage

All secrets are encrypted at rest. Two options are supported:

- **agenix** — age + SSH host keys. Simpler. Best for personal use.
- **sops-nix** — sops + age/PGP. Better for YAML/JSON/TOML with
  multiple recipients.

We will start with **agenix** because BalonixOS is single-user and
the SSH-key flow is the easiest to get right.

### Decryption

Secrets are decrypted once at boot by the agenix activation script
and dropped into the volatile tmpfs at `/run/agenix/<name>`. They
**never** touch the Nix store or persistent disk in cleartext.

### Access

A Nix module that needs a secret only references its path:

```nix
services.obs-webhook.urlFile = config.balonix.secrets.obsWebhookFile;
# /run/agenix/obs-webhook, owned by root, readable by "obs" group
```

The *value* of the secret stays out of the Nix evaluation result.

## The Local Agent's Boundaries

The Local Agent is the most dangerous component in the system, so
it gets the most restrictions.

### What it can do

- Query indexed workspace state (`state/` + `sqlite-vec` / FTS5) with strict Level boundaries.
- Write Takt-1/2 state and generated KDL into `state/` (ADR-0008).
- Propose or apply validated Takt-3 declarative fragments in `~/balonix-personal/settings/modules/**/*.nix` (ADR-0013) through Polkit `balonix-rebuild`.
- Append local OS daemon audit logs to `~/balonix-personal/settings/agent-logs.md`.
- Call **registered talents** via Balo's Rust orchestrator (`balonixos-orchestrator`).

### What it can NEVER do

- ❌ Run `sudo` or anything privileged directly.
- ❌ Read Level 0 secret values (blocked at kernel level by `fanotify` + `ProtectHome=tmpfs`).
- ❌ Modify Level 1 (`platform/`) directly.
- ❌ Edit files outside `state/` or validated `~/balonix-personal/settings/modules/**/*.nix` (`~/balonix-personal/level0-secrets/` is Zone Black).
- ❌ Skip the Rust validator / `gate_post_llm_tool_call`. Every intent must round-trip through it.

### How a request flows

```
User says: "Install OBS and Resolve with all codecs."
              │
              ▼
   Local LLM (on-demand llama-server, ProtectHome=tmpfs)
              │  produces
              ▼
   [ACTION: ...] / Structured Intent
              │
              ▼
   Balo — Rust Orchestrator (validator + SafetyCage)
              │  1. parses & checks completeness (ADR-0015)
              │  2. checks Zone / Talent allowlist
              │  3. checks package allowlist in nixpkgs
              │  4. generates settings/modules/*.nix patch (ADR-0013)
              │  5. runs `nix flake check` / `nixos-rebuild test` (Polkit)
              ▼
   Result: "Here is the diff. Apply?"
              │
              ▼
   User confirms → `nixos-rebuild switch` → audit log entry
```

If any step fails, the request is **aborted** and the user gets a
plain-language explanation. The agent never gets to "try things and
see."

## Validation First (BalonixOS motto)

A change is only accepted if:

1. The Nix module compiles (`nix flake check`).
2. The system builds (`nixos-rebuild build`).
3. The dry-run succeeds (`nixos-rebuild test`).
4. The user (for big changes) confirms.

We never `switch` straight from an agent action. Always `test` first.
This is what makes a hallucinated or buggy change non-destructive —
the previous generation is still bootable.

## Audit Trail

Local OS agent actions are appended to `~/balonix-personal/settings/agent-logs.md`
(while IDE-agent development logs go to `~/Projects/balonix-agent-logs.md`, and `balo-immune v0 (experimental)` records kernel-gate events to its JSONL audit log):

```
## 2026-06-21 21:30 — InstallApplications
Intent: { skill: "InstallApplications", apps: ["obs", "kdenlive"] }
Validation: passed (both packages in nixpkgs, no secrets touched)
Nix eval: ok
Result: applied, generation 42
```

This file is human-readable, greppable, and easy to review weekly.

## Architektur der Isolation (Threat Model & Kernel-Primitives)

Um den Host vor bösartigem Code, manipulierten Drittanbieter-Tools (`pip`, `npm`, externe Binaries) oder Prompt-Injection-Angriffen auf KI-Agenten zu schützen, setzt BalonixOS auf eine strikte **Sandboxing-Architektur auf Basis von Linux-Kernel-Primitives** (`scripts/balonix-sandbox` via Bubblewrap):

| Vektor | Risiko durch den Agenten | Gegenmaßnahme auf Kernel- / Namespace-Ebene |
| :--- | :--- | :--- |
| **Credential Exfiltration** | Lesen von `~/.ssh`, `~/.aws`, `~/.config` via Prompt Injection | **Mount-Namespace (`CLONE_NEWNS`):** Kein Mount von `$HOME`; leeres flüchtiges `tmpfs` als Home-Verzeichnis (`--strict-home`) bzw. gezielte `tmpfs`-Maskierung aller Secret-Pfade. Geheimnisse existieren physisch nicht im Dateisystem des Jail-Prozesses. |
| **Persistenz & Backdoors** | Manipulation von `~/.bashrc`, Autostarts, `systemd`-Units oder lokalen `.git/hooks` | **Strikte Write-Boundaries:** `/nix/store` und `/etc` sind read-only (`--ro-bind`). Schreibzugriff gilt nur für `$PWD` und `/tmp` (RAM), wobei ausführbare Metadaten im Workspace (`.git/hooks`, `.git/config`) per `--ro-bind-try` schreibgeschützt maskiert werden. |
| **Display & IPC Snooping** | Keylogging, Screenshotting oder Clipboard-Diebstahl über Wayland/X11/DBus | **IPC-Namespace (`CLONE_NEWIPC`):** `--clearenv` reicht `$XDG_RUNTIME_DIR` und `WAYLAND_DISPLAY` nicht durch; `/run` ist ein leeres `tmpfs`. Keine Socket-Verbindung zur Niri-Sitzung oder zum Host-DBus möglich. |
| **Prozess-Injektion & Escape** | `ptrace` auf Host-Prozesse, `TIOCSTI`-TTY-Hijacking oder Ausbruch über Daemons | **PID- & Session-Isolation (`CLONE_NEWPID`):** Prozess läuft als PID 1 in eigener Terminal-Session (`--new-session` / `setsid`), gekoppelt mit `--die-with-parent` und `PR_SET_NO_NEW_PRIVS`. |
| **Lokales Netzwerk (SSRF)** | Zugriff auf lokale Services (`127.0.0.1`, Router, Cloud-Metadaten) | **Netzwerk-Namespace (`CLONE_NEWNET`):** Standardmäßig vollständige Netzwerk-Isolation (`--unshare-net`). Bei explizitem Netzzugriff (`--net`) optional über isolierten User-Space-Stack (z. B. `slirp4netns`). |

### Defense-in-Depth Zusammenspiel:
1. **In-Jail Isolation (Prävention):**
   - Nicht-freigegebene Skripte oder Agenten-Tools laufen über `balonix-sandbox` (`bwrap`) in ephemeren Kernel-Namespaces (maskiertes `$HOME`, isoliertes PWD, `--new-session`).
   - Alle lokalen KI-Daemons (`balonix-harness`, `balonix-llama-server`, `balonix-embed-server`) laufen mit systemd-Sandboxing (`ProtectHome = "tmpfs"` + explizite Path-Whitelists) und optionaler **Landlock LSM** Prozess-Isolation (`balo-immune landlock-exec`).
2. **Kernel-Gate & Immunsystem (`balo-immune v0 (experimental)`, ADR-0017):**
   - **Synchrones Kernel-`fanotify`-Gate (`FAN_OPEN_PERM`):** Geschützte Vault-Pfade (`~/.ssh`, `~/.gnupg`, `/run/agenix`, Browser-Tresore, Kryptowallets) werden bereits *vor* Rückkehr des `open()`-Syscalls im Kernel abgefangen und in Mikrosekunden gegen eine A0-Allowlist geprüft oder per `FAN_DENY` (`EPERM`) blockiert.
   - **Nix-Closure-CVE-Scanner (`scan-closure`) & Audit-Journal:** Prüft deklarative Store-Closures periodisch auf bekannte Schwachstellen und protokolliert jede Gate-Entscheidung in `immune_audit.jsonl`.
   - **Gezielte Reaktion:** Mitigations wahren Wayland-Immunität (sichtbare Niri-Fenster werden nicht pauschal eingefroren).
3. **Write-Fence & Btrfs-Snapshotting (Heilung):** Jede Mutation durch Takt 1/2/3 bleibt auf `state/` (ADR-0008) bzw. Polkit-geprüfte `settings/modules/**/*.nix`-Fragmente (ADR-0013) begrenzt und wird durch 0-Byte Copy-on-Write Snapshots (`undo`) sowie atomare NixOS-Generationen abgesichert.

---

## Threat Model Summary

| Threat | Mitigation |
|--------|-----------|
| Disk stolen | LUKS2 + Lanzaboote Signed UKI + `systemd-pcrlock` TPM2 + ZRAM-first encrypted hibernation (ADR-0016) |
| Repo leaked | Generic OS (`~/balonixOS`) has 0 secrets; `~/balonix-personal` keeps `.age` encrypted at rest, no plaintext in git history |
| AI agent hallucinates bad package name | Rust validator + Nix eval fail = request rejected |
| AI agent or Rogue NPM/PyPI package reads SSH/GPG/Browser vaults | `ProtectHome=tmpfs` + Landlock LSM + Kernel `fanotify` `FAN_OPEN_PERM` (`FAN_DENY` in ~150 µs, ADR-0017) |
| AI agent tries to read /etc/shadow | Level 3 has no root, no permission |
| Prompt injection via web page or Primary Selection | Lazy clipboard probing + `ambient_context` tainting (`ReadOnlyCognitive` mode) + local LLM only |
| Compromised package in nixpkgs | Closure CVE scanner + atomic rollback (`nixos-rebuild --rollback` or previous UKI generation) |
| User accidentally approves bad change | Polkit `balonix-rebuild` (`runuser` + `flock`) + `nixos-rebuild test` first + easy rollback |
