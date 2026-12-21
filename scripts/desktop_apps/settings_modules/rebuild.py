"""Übernahme einer neuen Systemgeneration (ADR-0012, Takt `generation`).

Die Einstellungs-App läuft als Benutzer und darf keine Generation bauen. Der
einzige erlaubte Weg ist ein Dienst, den Polkit genau für `start` freigibt:

    systemctl start balonix-rebuild.service   →  nixos-rebuild switch

Was hier passiert, ist bewusst *nicht* geraten: „Was wartet?" wird aus dem
Dateialter abgeleitet — die `settings/*.nix`, die nach der letzten Übernahme
geändert wurden. Das ist dateigenau, nicht feldgenau; feldgenau wäre ein
`nix eval` gegen den laufenden Stand und ist teurer.

`applied.json` schreibt der Dienst selbst, nach erfolgreichem Wechsel. Damit
gibt es genau eine Wahrheit darüber, was schon im System angekommen ist.
"""

import json
import os
import shlex
import subprocess

from .common import BALONIX_DIR, BALONIX_PERSONAL_DIR, FLAKE_TARGET_DIR

UNIT = "balonix-rebuild.service"
ROLLBACK_UNIT = "balonix-rollback.service"
STATE_DIR = os.path.join(os.path.realpath(BALONIX_DIR), "state", "rebuild")
QUEUE_FILE = os.path.join(STATE_DIR, "queue.json")
APPLIED_FILE = os.path.join(STATE_DIR, "applied.json")
# Der letzte Anlauf gehört dem Benutzer, nicht dem Dienst: `state/rebuild/`
# legt der root-Dienst an, dort könnte die App nicht schreiben.
LAST_FILE = os.path.expanduser("~/.cache/balonix/rebuild-last.json")
SETTINGS_DIR = os.path.join(os.path.realpath(BALONIX_PERSONAL_DIR), "settings")

# Dateien im Einstellungsordner, die eine Generation auslösen können.
NIX_SUFFIX = ".nix"


def _read_json(path, default):
    try:
        with open(path, encoding="utf-8") as handle:
            data = json.load(handle)
        return data if isinstance(data, dict) else default
    except (OSError, ValueError):
        return default


def applied():
    """Was zuletzt übernommen wurde: Generation, Zeitpunkt, Einträge."""
    data = _read_json(APPLIED_FILE, {})
    data.setdefault("generation", "")
    data.setdefault("at", "")
    data.setdefault("items", [])
    return data


def applied_epoch():
    """Zeitpunkt der letzten Übernahme als Sekunden (0, wenn unbekannt)."""
    stamp = applied().get("at") or ""
    if not stamp:
        return 0
    try:
        import datetime

        return datetime.datetime.fromisoformat(stamp).timestamp()
    except ValueError:
        return 0


def pending_files():
    """Nix-Dateien im Einstellungsordner, die seit der letzten Übernahme
    oder gegenüber dem Git-Stand geändert wurden.
    """
    since = applied_epoch()
    seen = {}
    now_ts = __import__("time").time()

    # 0. Explizite Rebuild-Queue (state/rebuild/queue.json) aus nix_engine auslesen
    q_data = _read_json(QUEUE_FILE, {})
    for rel_name in (q_data.get("items") or []):
        rel_name = str(rel_name).strip()
        if not rel_name:
            continue
        full_path = os.path.join(SETTINGS_DIR, rel_name)
        try:
            stamp = os.path.getmtime(full_path) if os.path.exists(full_path) else now_ts
        except OSError:
            stamp = now_ts
        seen[rel_name] = {
            "name": rel_name,
            "path": full_path,
            "changed": int(stamp),
            "age": int(max(0, now_ts - stamp)),
        }

    # 1. Git-Status für settings/*.nix und installed-packages.nix prüfen (funktioniert
    #    auch dann sofort, wenn applied.json noch nie geschrieben wurde!)
    real_repo = os.path.realpath(BALONIX_DIR)
    real_personal = os.path.realpath(BALONIX_PERSONAL_DIR)
    try:
        candidates = []
        done_p = subprocess.run(
            ["git", "-C", real_personal, "status", "--porcelain", "--", "settings/"],
            capture_output=True, text=True, timeout=4,
        )
        if done_p.returncode == 0:
            candidates.extend((real_personal, ln) for ln in (done_p.stdout or "").splitlines())
        if real_personal != real_repo:
            done_o = subprocess.run(
                ["git", "-C", real_repo, "status", "--porcelain", "--", "system/llm-agent/installed-packages.nix"],
                capture_output=True, text=True, timeout=4,
            )
            if done_o.returncode == 0:
                candidates.extend((real_repo, ln) for ln in (done_o.stdout or "").splitlines())
        for base_dir, line in candidates:
            if len(line) < 4:
                continue
            rel_repo = line[3:].strip().strip('"')
            if " -> " in rel_repo:
                rel_repo = rel_repo.split(" -> ", 1)[1].strip()
            if not rel_repo.endswith(NIX_SUFFIX):
                continue
            full_path = os.path.join(base_dir, rel_repo)
            if not os.path.exists(full_path):
                continue
            rel_name = (
                os.path.relpath(full_path, SETTINGS_DIR)
                if full_path.startswith(SETTINGS_DIR + os.sep)
                else rel_repo
            )
            try:
                stamp = os.path.getmtime(full_path)
            except OSError:
                stamp = now_ts
            seen[rel_name] = {
                "name": rel_name,
                "path": full_path,
                "changed": int(stamp),
                "age": int(max(0, now_ts - stamp)),
            }
    except Exception:
        pass

    # 2. Zusätzlich Zeitstempel gegen applied.json prüfen (falls vorhanden)
    if since > 0:
        for root_dir, _dirs, files in os.walk(SETTINGS_DIR):
            for name in sorted(files):
                if not name.endswith(NIX_SUFFIX):
                    continue
                path = os.path.join(root_dir, name)
                rel_name = os.path.relpath(path, SETTINGS_DIR)
                if rel_name in seen:
                    continue
                try:
                    stamp = os.path.getmtime(path)
                except OSError:
                    continue
                if stamp > since:
                    seen[rel_name] = {
                        "name": rel_name,
                        "path": path,
                        "changed": int(stamp),
                        "age": int(max(0, now_ts - stamp)),
                    }

    result = list(seen.values())
    result.sort(key=lambda item: item["name"])
    return result


def _systemctl(*args, timeout=10):
    try:
        done = subprocess.run(
            ["systemctl", *args],
            capture_output=True, text=True, timeout=timeout,
        )
        return done.returncode, (done.stdout or "").strip(), (done.stderr or "").strip()
    except (OSError, subprocess.SubprocessError) as exc:
        return -1, "", str(exc)


def state():
    """Zustand des Übernahme-Dienstes: idle · running · failed · unavailable."""
    runtime_dir = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    task_file = os.path.join(runtime_dir, "balonix", "active_task.json")
    if os.path.exists(task_file):
        task_data = _read_json(task_file, {})
        if task_data.get("type") == "system_rebuild" and task_data.get("status") == "running":
            return {"state": "running", "detail": "job_runner"}

    code, out, err = _systemctl("is-active", UNIT)
    if code < 0:
        return {"state": "unavailable", "detail": err or "systemctl nicht erreichbar"}
    active = (out or "").strip()
    mapping = {
        "activating": "running",
        "active": "running",
        "reloading": "running",
        "deactivating": "running",
    }
    if active in mapping:
        return {"state": mapping[active], "detail": active}
    if active == "failed":
        return {"state": "failed", "detail": _last_result()}
    return {"state": "idle", "detail": _last_result() if _failed_before() else ""}


def _failed_before():
    code, out, _ = _systemctl("show", "-p", "Result", "--value", UNIT, timeout=5)
    return code == 0 and out not in ("", "success")


def _last_result():
    _, active, _ = _systemctl("is-active", UNIT, timeout=5)
    code, result, _ = _systemctl("show", "-p", "Result", "--value", UNIT, timeout=5)
    if code != 0:
        return ""
    if result in ("", "success"):
        return "erfolgreich" if active == "active" else ""
    return result


def _remember(result):
    """Merkt sich den letzten Anlauf, damit die Oberfläche ihn zeigen kann.

    Ohne das wäre ein abgelehnter Anmeldeversuch unsichtbar: Der Dienst startet
    nicht, der Status sieht unverändert aus, und der Nutzer drückt noch einmal.
    """
    try:
        import datetime

        os.makedirs(STATE_DIR, exist_ok=True)
        payload = dict(result)
        payload["at"] = datetime.datetime.now().astimezone().isoformat(timespec="seconds")
        with open(LAST_FILE, "w", encoding="utf-8") as handle:
            json.dump(payload, handle, ensure_ascii=False)
    except OSError:
        pass


def start():
    """Stößt die Übernahme an. Kehrt sofort zurück (`--no-block`).

    Der Anmelde-Dialog kommt vom Polkit-Agenten. Fehlt er, antwortet systemd
    mit „Interactive authentication required" — das wird hier übersetzt, statt
    den Fehler roh an die Oberfläche zu geben.
    """
    outcome = _start()
    _remember(outcome)
    return outcome


def _start():
    # 1. Primärer Weg: systemd-Unit über Polkit starten
    code, load_state, _ = _systemctl("show", "-p", "LoadState", "--value", UNIT, timeout=5)
    unit_exists = not (code == 0 and load_state == "not-found")
    if unit_exists:
        code, _, err = _systemctl("start", "--no-block", UNIT, timeout=15)
        if code == 0:
            return {"ok": True, "message": "System-Build gestartet"}
    else:
        err = f"Unit {UNIT} nicht gefunden"

    # 2. Zuverlässiger GUI-Fallback über balonix_job_runner + balonix-sudo
    real_repo = os.path.realpath(BALONIX_DIR)
    flake_dir = os.path.realpath(FLAKE_TARGET_DIR)
    runner = os.path.join(real_repo, "scripts", "launcher", "balonix_job_runner.py")
    sudo_wrapper = os.path.join(real_repo, "scripts", "desktop_apps", "balonix-sudo")
    if os.path.exists(sudo_wrapper):
        target_cmd = (
            f"systemctl start {UNIT}"
            if unit_exists
            else f"nixos-rebuild switch --flake {shlex.quote(flake_dir)}#desktop"
        )
        cmd_str = (
            f"{sudo_wrapper} --action 'System-Generation bauen' "
            f"--reason 'Deklarative NixOS-Einstellungen aus Build-Ansicht übernehmen' "
            f"{target_cmd}"
        )
        try:
            if os.path.exists(runner):
                subprocess.Popen(
                    [
                        "python3", runner, "start",
                        "--title", "System-Generation bauen (Rebuild)",
                        "--type", "system_rebuild",
                        "--cmd", cmd_str,
                    ],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            else:
                subprocess.Popen(
                    ["/bin/sh", "-c", cmd_str],
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            return {"ok": True, "message": "Passwort-Dialog für System-Build geöffnet"}
        except OSError as exc:
            err = str(exc)

    text = (err or "").lower()
    if "interactive authentication required" in text or "access denied" in text:
        return {
            "ok": False,
            "message": "Anmeldung nicht möglich — kein Polkit-Agent aktiv oder abgelehnt.",
        }
    if "not found" in text or "no such file" in text:
        return {
            "ok": False,
            "message": "Der Dienst " + UNIT + " ist nicht eingerichtet (System-Neubau nötig).",
        }
    return {"ok": False, "message": (err or "Unbekannter Fehler")[:200]}


def list_generations(limit=10):
    """Liest die vorhandenen Systemgenerationen sicher und ohne Root-Lock aus /nix/var/nix/profiles/."""
    base = "/nix/var/nix/profiles"
    if not os.path.exists(base):
        return []
    try:
        import datetime, re
        system_link = os.path.join(base, "system")
        current_target = os.path.basename(os.readlink(system_link)) if os.path.exists(system_link) else ""
        current_num = int(current_target.split("-")[1]) if "-" in current_target else -1
        gens = []
        for entry in os.listdir(base):
            m = re.match(r"^system-(\d+)-link$", entry)
            if m:
                num = int(m.group(1))
                link_path = os.path.join(base, entry)
                st = os.lstat(link_path)
                dt = datetime.datetime.fromtimestamp(st.st_mtime).strftime("%d.%m.%Y %H:%M")
                gens.append({
                    "id": num,
                    "current": num == current_num,
                    "date": dt,
                })
        gens.sort(key=lambda x: x["id"], reverse=True)
        return gens[:limit]
    except Exception:
        return []


def start_rollback():
    """Stößt den Rollback auf die vorherige Generation an."""
    code, load_state, _ = _systemctl("show", "-p", "LoadState", "--value", ROLLBACK_UNIT, timeout=5)
    if code == 0 and load_state == "not-found":
        return {
            "ok": False,
            "message": "Der Dienst " + ROLLBACK_UNIT + " ist nicht eingerichtet (System-Neubau nötig).",
        }
    code, _, err = _systemctl("start", "--no-block", ROLLBACK_UNIT, timeout=15)
    if code == 0:
        return {"ok": True, "message": "Rollback gestartet"}
    text = (err or "").lower()
    if "interactive authentication required" in text or "access denied" in text:
        return {
            "ok": False,
            "message": "Anmeldung nicht möglich — kein Polkit-Agent aktiv oder abgelehnt.",
        }
    return {"ok": False, "message": (err or "Unbekannter Fehler")[:200]}


def status():
    """Alles, was die Oberfläche braucht — in einem Aufruf."""
    info = applied()
    return {
        "applied": info,
        "pending": pending_files(),
        "state": state(),
        "last": _read_json(LAST_FILE, {}),
        "generations": list_generations(5),
    }
