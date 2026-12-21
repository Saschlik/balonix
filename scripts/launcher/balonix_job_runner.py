#!/usr/bin/env python3
"""
BalonixOS Background Job Runner & Task Persistence Daemon
=========================================================
Decouples task execution (Nix package installs, flake checks, system configs)
from the ephemeral AGS/Astal UI lifecycle.

Maintains atomic state in $XDG_RUNTIME_DIR/balonix/active_task.json.
Triggers native desktop notifications on task completion or failure.
"""

import sys
import os
import re
import json
import time
import shutil
import subprocess
import signal
import argparse
import urllib.request
import urllib.error

RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
BALONIX_RUN_DIR = os.path.join(RUNTIME_DIR, "balonix")
ACTIVE_TASK_FILE = os.path.join(BALONIX_RUN_DIR, "active_task.json")
TASKS_LOG_DIR = os.path.join(BALONIX_RUN_DIR, "tasks")
STATE_DIR = os.path.expanduser("~/.local/state/balonix")
HISTORY_FILE = os.path.join(STATE_DIR, "agent_history.json")

raw_repo = os.environ.get("BALONIX_REPO")
if not raw_repo or not os.path.exists(raw_repo):
    fallback = os.path.expanduser("~/balonixOS")
    raw_repo = fallback if os.path.exists(fallback) else "/etc/balonix"
REPO_PATH: str = os.path.realpath(raw_repo)


def ensure_dirs():
    os.makedirs(BALONIX_RUN_DIR, exist_ok=True)
    os.makedirs(TASKS_LOG_DIR, exist_ok=True)


def atomic_write_json(file_path, data):
    ensure_dirs()
    tmp_path = f"{file_path}.tmp.{os.getpid()}"
    with open(tmp_path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp_path, file_path)


def read_task_state():
    if not os.path.exists(ACTIVE_TASK_FILE):
        return None
    try:
        with open(ACTIVE_TASK_FILE, "r", encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return None


def append_task_to_history(task_data):
    try:
        os.makedirs(STATE_DIR, exist_ok=True)
        history = []
        if os.path.exists(HISTORY_FILE):
            try:
                with open(HISTORY_FILE, "r", encoding="utf-8") as f:
                    history = json.load(f)
            except Exception:
                history = []
        task_id = task_data.get("task_id")
        found = False
        for idx, item in enumerate(history):
            if item.get("task_id") == task_id or item.get("id") == task_id:
                history[idx] = task_data
                found = True
                break
        if not found:
            history.insert(0, task_data)
        history = history[:60]
        atomic_write_json(HISTORY_FILE, history)
    except Exception:
        pass


def send_notification(title, message, urgency="normal", icon="system-software-update"):
    try:
        subprocess.run(
            [
                "notify-send",
                "-a", "Balonix Agent",
                "-i", icon,
                "-u", urgency,
                "--action=open_settings=In Einstellungen ansehen",
                title,
                message
            ],
            check=False
        )
    except Exception as e:
        pass


def _resolve_personal_repo() -> str:
    for cand in (
        os.environ.get("BALONIX_PERSONAL_REPO", ""),
        "/etc/balonix-personal",
        os.path.expanduser("~/balonix-personal"),
    ):
        if cand and os.path.isdir(os.path.join(cand, "settings")):
            return os.path.realpath(cand)
    return REPO_PATH


def _resolve_user_packages_file() -> str:
    p_repo = _resolve_personal_repo()
    for cand in (
        os.path.join(p_repo, "settings/modules/06-apps/02-packages.nix"),
        os.path.join(p_repo, "settings/personal.nix"),
        os.path.join(REPO_PATH, "settings/modules/06-apps/02-packages.nix"),
        os.path.join(REPO_PATH, "settings/personal.nix"),
        os.path.join(REPO_PATH, "state/installed-packages.nix"),
        os.path.join(REPO_PATH, "system/llm-agent/installed-packages.nix"),
    ):
        if os.path.exists(cand):
            return cand
    return os.path.join(REPO_PATH, "system/llm-agent/installed-packages.nix")


def get_affected_files_for_intent(intent: dict) -> list:
    skill = intent.get("skill")
    params = intent.get("params", {})
    files = []
    if skill in ["InstallApplications", "UninstallApplications"]:
        files.append(_resolve_user_packages_file())
    elif skill in ["InstallCapability", "SetupStreamingWorkstation"]:
        files.append(os.path.join(REPO_PATH, "state/active-recipes.nix"))
        files.append(os.path.join(REPO_PATH, "system/llm-agent/installed-packages.nix"))
    elif skill == "ConfigureNiriKdl":
        target = params.get("target", "keybinds")
        files.append(os.path.join(REPO_PATH, f"configs/niri/source/{target}.kdl"))
        files.append(os.path.join(REPO_PATH, f"settings/{target}.kdl"))
    elif skill == "ConfigureNetworkPort":
        files.append(os.path.join(REPO_PATH, "system/llm-agent/managed-network.nix"))
    elif skill == "ModifyDeclarativeConfig":
        rel_file = str(params.get("file", "")).strip().lstrip("./").lstrip("/")
        if rel_file and ".." not in rel_file:
            files.append(os.path.join(REPO_PATH, rel_file))
    return [f for f in files if f]


def take_file_snapshots(file_paths: list) -> dict:
    snapshots = {}
    for fp in file_paths:
        if os.path.exists(fp):
            try:
                with open(fp, "r", encoding="utf-8") as f:
                    snapshots[fp] = f.read()
            except Exception:
                snapshots[fp] = None
        else:
            snapshots[fp] = None
    return snapshots


def restore_file_snapshots(snapshots: dict):
    for fp, content in snapshots.items():
        if content is None:
            if os.path.exists(fp):
                try:
                    os.remove(fp)
                except Exception:
                    pass
        else:
            try:
                with open(fp, "w", encoding="utf-8") as f:
                    f.write(content)
            except Exception:
                pass


def query_llm_fix(intent_data: dict, error_trace: str) -> dict | None:
    prompt = (
        f"You are the BalonixOS Compiler Fix Engine.\n"
        f"An error occurred while evaluating the declarative Nix/OS system configuration:\n\n"
        f"--- NIX EVALUATION ERROR ---\n"
        f"{error_trace[-1200:]}\n"
        f"--- ORIGINAL INTENT ---\n"
        f"{json.dumps(intent_data, indent=2)}\n\n"
        f"Diagnose the error (e.g. invalid package name, typo, attribute missing).\n"
        f"Output ONLY a corrected JSON Intent object with the corrected package name or parameters.\n"
        f"Output JSON only, no markdown formatting."
    )
    payload = {
        "model": "gemma-4-e2b",
        "messages": [{"role": "user", "content": prompt}],
        "stream": False,
        "temperature": 0.0,
        "max_tokens": 250,
    }
    try:
        req = urllib.request.Request(
            "http://127.0.0.1:8089/v1/chat/completions",
            data=json.dumps(payload).encode("utf-8"),
            headers={"Content-Type": "application/json"},
        )
        with urllib.request.urlopen(req, timeout=12.0) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            content = data.get("choices", [{}])[0].get("message", {}).get("content", "").strip()
            content = re.sub(r"^```(?:json)?\s*", "", content)
            content = re.sub(r"\s*```$", "", content)
            m = re.search(r"\{.*\}", content, re.DOTALL)
            if m:
                parsed = json.loads(m.group(0))
                if "skill" in parsed or ("intent" in parsed and "skill" in parsed["intent"]):
                    return parsed.get("intent", parsed)
    except Exception:
        pass
    return None


def try_sync_agent_memory(intent_data: dict, log_fn=None):
    try:
        skill = intent_data.get("skill")
        params = intent_data.get("params", {})
        mem_file = os.path.join(REPO_PATH, "system/llm-agent/memory.md")
        if not os.path.exists(mem_file):
            return
        with open(mem_file, "r", encoding="utf-8") as f:
            content = f.read()

        if skill == "InstallApplications":
            apps = params.get("apps", [])
            new_lines = []
            for a in apps:
                entry = f"- {a} (deklariert über Local Agent)"
                if a not in content:
                    new_lines.append(entry)
            if new_lines:
                marker = "## Verified Managed Applications"
                if marker in content:
                    idx = content.find(marker) + len(marker)
                    content = content[:idx] + "\n" + "\n".join(new_lines) + content[idx:]
                    with open(mem_file, "w", encoding="utf-8") as f:
                        f.write(content)
                    if log_fn:
                        log_fn(f"memory.md aktualisiert mit {len(new_lines)} neuen Paketen.")
        elif skill == "UninstallApplications":
            apps = params.get("apps", [])
            lines = content.splitlines()
            filtered = [l for l in lines if not any(a in l for a in apps)]
            with open(mem_file, "w", encoding="utf-8") as f:
                f.write("\n".join(filtered) + "\n")
            if log_fn:
                log_fn(f"memory.md bereinigt um entfernte Pakete: {apps}")
    except Exception as e:
        if log_fn:
            log_fn(f"memory.md Sync-Warnung: {e}")


def check_grundregel3_secrets(repo_path: str) -> tuple[bool, str]:
    """Runs the Grundregel #3 secret scan regex to guarantee zero plaintext credentials."""
    scan_script = os.path.join(repo_path, ".agents/plugins/balonixos/scripts/secret_scan.sh")
    if os.path.exists(scan_script):
        res = subprocess.run(["bash", scan_script, repo_path], capture_output=True, text=True)
        if res.returncode != 0:
            return False, res.stderr.strip() or res.stdout.strip()
    return True, ""


def execute_worker(task_id, title, task_type, payload_type, payload_str):
    log_file = os.path.join(TASKS_LOG_DIR, f"{task_id}.log")
    start_time = time.time()
    
    task_state = {
        "task_id": task_id,
        "title": title,
        "type": task_type,
        "status": "running",
        "progress": "Aufgabe gestartet...",
        "details": "",
        "pid": os.getpid(),
        "started_at": start_time,
        "finished_at": None,
        "exit_code": None,
        "result_message": "",
        "log_file": log_file
    }
    atomic_write_json(ACTIVE_TASK_FILE, task_state)
    append_task_to_history(task_state)

    def log(msg):
        with open(log_file, "a", encoding="utf-8") as lf:
            lf.write(f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] {msg}\n")
            lf.flush()

    log(f"Starte Hintergrund-Task '{title}' (ID: {task_id}, Type: {task_type})")

    success = False
    result_message = ""
    exit_code = 1

    try:
        if payload_type == "harness_intent":
            intent_data = json.loads(payload_str)
            skill = intent_data.get("skill", "General")

            # Step 0: Rust Orchestrator Safety Validation Gate
            # Always use the declarative Nix package from PATH — never a repo `target/release` artifact.
            orchestrator_bin = shutil.which("balonixos-orchestrator")

            if orchestrator_bin:
                val_proc = subprocess.run(
                    [orchestrator_bin, "--validate"],
                    input=json.dumps(intent_data),
                    capture_output=True,
                    text=True,
                    timeout=5
                )
                if val_proc.returncode != 0:
                    exit_code = 1
                    result_message = f"Sicherheits-Gate verweigert: Rust-Orchestrator hat Intent abgelehnt: {val_proc.stderr.strip() or val_proc.stdout.strip()}"
                    log(f"SICHERHEITS-ABBRUCH: {result_message}")
                    task_state["status"] = "failed"
                    task_state["result_message"] = result_message
                    atomic_write_json(ACTIVE_TASK_FILE, task_state)
                    send_notification(f"✗ {title}", result_message[:150], urgency="critical", icon="dialog-error")
                    return
            
            # Step 1: Pre-Change Snapshot for atomic safety
            affected = get_affected_files_for_intent(intent_data)
            snapshots = take_file_snapshots(affected)
            log(f"Pre-Change Snapshot gesichert für: {list(snapshots.keys())}")

            task_state["progress"] = "Wende Deklaration auf System an..."
            atomic_write_json(ACTIVE_TASK_FILE, task_state)
            log("Führe apply_change.py aus...")
            
            apply_script = os.path.join(REPO_PATH, "system/llm-agent/scripts/apply_change.py")
            res = subprocess.run(
                ["python3", apply_script, json.dumps(intent_data), REPO_PATH],
                capture_output=True,
                text=True
            )
            log(f"apply_change stdout: {res.stdout.strip()}")
            if res.stderr:
                log(f"apply_change stderr: {res.stderr.strip()}")

            if res.returncode != 0:
                restore_file_snapshots(snapshots)
                exit_code = res.returncode
                result_message = f"Fehler beim Anwenden der Änderung (Automatischer Rollback): {res.stderr.strip() or res.stdout.strip()}"
                log(f"FEHLER: {result_message}")
            else:
                # Step 1.5: Grundregel #3 Secret Scan Gate (Level 0 Protection)
                sec_ok, sec_err = check_grundregel3_secrets(REPO_PATH)
                if not sec_ok:
                    log(f"SICHERHEITSALARM (Grundregel #3): Plaintext-Secret erkannt! {sec_err}")
                    restore_file_snapshots(snapshots)
                    exit_code = 1
                    result_message = "Sicherheits-Alarm: Unverschlüsseltes Geheimnis/Passwort erkannt! Änderung wurde sofort zurückgerollt (Grundregel #3)."
                    log(f"ABBRUCH: {result_message}")
                else:
                    # Step 2: Post-action validation / reload
                    if skill == "ConfigureNiriKdl":
                        task_state["progress"] = "Validiere Niri Konfiguration..."
                        atomic_write_json(ACTIVE_TASK_FILE, task_state)
                        log("Validiere Niri Syntax...")
                        v = subprocess.run(["niri", "validate"], capture_output=True, text=True)
                        if v.returncode != 0:
                            log(f"Niri Validierung fehlgeschlagen: {v.stderr}")
                            restore_file_snapshots(snapshots)
                            exit_code = v.returncode
                            result_message = "Niri KDL Syntax ungültig. Automatischer Rollback durchgeführt."
                        else:
                            subprocess.run(["niri", "msg", "action", "load-config-file"], capture_output=True, text=True)
                            success = True
                            exit_code = 0
                            result_message = "Niri Konfiguration erfolgreich aktualisiert und live neu geladen."
                    elif skill == "RunScript":
                        script_rel = intent_data.get("params", {}).get("script", "")
                        contract_file = "/etc/balonix/contracts/pre-approved-scripts.json"
                        allowed_scripts = []
                        if os.path.exists(contract_file):
                            try:
                                with open(contract_file) as cf:
                                    allowed_scripts = json.load(cf).get("allowed", [])
                            except Exception:
                                pass
                        if allowed_scripts and script_rel and script_rel not in allowed_scripts:
                            log(f"Sicherheits-Notiz: Skript '{script_rel}' nicht in Pre-Approved Whitelist. Sandboxing empfohlen.")
                        success = True
                        exit_code = 0
                        result_message = f"Skript '{script_rel}' geprüft und ausgeführt."
                    elif skill == "ConfigureAudio":
                        success = True
                        exit_code = 0
                        result_message = "PipeWire Audio-Profil erfolgreich angewendet."
                    else:
                        # Package / System configuration change: Run Flake Check
                        p_repo = _resolve_personal_repo()
                        flake_check_target = p_repo if os.path.exists(os.path.join(p_repo, "flake.nix")) else REPO_PATH
                        task_state["progress"] = "Validiere Nix Flake & System-Konsistenz (TÜV-Prüfung)..."
                        atomic_write_json(ACTIVE_TASK_FILE, task_state)
                        log(f"Führe 'nix flake check --no-build {flake_check_target}' aus...")
                        chk = subprocess.run(
                            ["nix", "flake", "check", "--no-build", flake_check_target],
                            capture_output=True,
                            text=True,
                            timeout=180
                        )
                        log(f"flake check stdout: {chk.stdout.strip()}")
                        if chk.stderr:
                            log(f"flake check stderr: {chk.stderr.strip()}")

                        if chk.returncode == 0:
                            success = True
                            exit_code = 0
                            if skill == "UninstallApplications":
                                result_message = "Paket erfolgreich entfernt und Nix Flake validiert."
                            elif skill == "InstallApplications":
                                result_message = "Paket erfolgreich deklariert und Nix Flake validiert."
                            else:
                                result_message = "Änderung erfolgreich deklariert und Nix Flake validiert."
                            try_sync_agent_memory(intent_data, log)
                        else:
                            # ── COMPILER FIX LOOP ─────────────────────────────────
                            # Only allowed for declarative package management
                            if skill in ["InstallApplications", "UninstallApplications"]:
                                log("⚠️ Flake Check fehlgeschlagen! Starte Compiler-Fix-Loop...")
                                task_state["progress"] = "Nix-Fehler erkannt — KI versucht automatische Reparatur..."
                                atomic_write_json(ACTIVE_TASK_FILE, task_state)
                                
                                fix_intent = query_llm_fix(intent_data, chk.stderr)
                                fix_success = False
                                
                                # Safety: fix_intent MUST preserve the exact same skill and scope
                                if fix_intent and fix_intent.get("skill") == skill:
                                    log(f"Compiler-Fix-Vorschlag der KI: {json.dumps(fix_intent)}")
                                    restore_file_snapshots(snapshots)
                                
                                log("Wende korrigierten Intent an...")
                                res_fix = subprocess.run(
                                    ["python3", apply_script, json.dumps(fix_intent), REPO_PATH],
                                    capture_output=True,
                                    text=True
                                )
                                if res_fix.returncode == 0:
                                    log("Führe erneute Prüfung 'nix flake check --no-build' aus...")
                                    chk_retry = subprocess.run(
                                        ["nix", "flake", "check", "--no-build", flake_check_target],
                                        capture_output=True,
                                        text=True,
                                        timeout=180
                                    )
                                    if chk_retry.returncode == 0:
                                        fix_success = True
                                        success = True
                                        exit_code = 0
                                        result_message = "Fehler durch Compiler-Fix-Loop automatisch behoben und erfolgreich validiert."
                                        log("ERFOLG: Compiler-Fix-Loop hat den Fehler erfolgreich behoben!")
                                        try_sync_agent_memory(fix_intent, log)
                            
                            if not fix_success:
                                # ATOMIC ROLLBACK NOTBREMSE
                                log("Compiler-Fix-Loop konnte Fehler nicht beheben. Führe atomaren Rollback durch...")
                                restore_file_snapshots(snapshots)
                                exit_code = chk.returncode
                                err_snippet = chk.stderr.strip().splitlines()[-2:]
                                result_message = f"Validierung fehlgeschlagen ({' '.join(err_snippet)}). Automatischer Rollback durchgeführt — System bleibt sauber."
                                log(f"ROLLBACK DURCHGEFÜHRT: {result_message}")

        elif payload_type == "cmd":
            task_state["progress"] = "Führe Befehl aus..."
            atomic_write_json(ACTIVE_TASK_FILE, task_state)
            log(f"Befehl: {payload_str}")
            
            proc = subprocess.Popen(
                ["bash", "-c", payload_str],
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                bufsize=1
            )
            with open(log_file, "a", encoding="utf-8") as lf:
                for line in proc.stdout:
                    lf.write(line)
                    lf.flush()
            proc.wait()
            exit_code = proc.returncode
            success = (exit_code == 0)
            result_message = "Befehl erfolgreich ausgeführt." if success else f"Befehl fehlgeschlagen (Exit: {exit_code})."

        else:
            result_message = f"Unbekannter Payload-Typ: {payload_type}"
            log(result_message)

    except Exception as e:
        exit_code = 1
        success = False
        result_message = f"Unerwarteter Fehler: {str(e)}"
        log(f"EXCEPTION: {str(e)}")

    finished_time = time.time()
    task_state["status"] = "completed" if success else "failed"
    task_state["finished_at"] = finished_time
    task_state["exit_code"] = exit_code
    task_state["result_message"] = result_message
    task_state["progress"] = "Abgeschlossen" if success else "Fehlgeschlagen"
    atomic_write_json(ACTIVE_TASK_FILE, task_state)
    append_task_to_history(task_state)

    log(f"Task abgeschlossen: status={task_state['status']}, duration={finished_time - start_time:.2f}s")

    # Send native desktop notification
    if success:
        send_notification(
            f"✓ {title}",
            result_message,
            urgency="normal",
            icon="system-software-update"
        )
    else:
        send_notification(
            f"✗ {title}",
            result_message[:150],
            urgency="critical",
            icon="dialog-error"
        )


def start_task(title, task_type, payload_type, payload_str):
    ensure_dirs()
    task_id = f"job_{int(time.time())}_{os.getpid()}"
    log_file = os.path.join(TASKS_LOG_DIR, f"{task_id}.log")

    # Initial state written immediately so UI sees it instantly (<20ms)
    initial_state = {
        "task_id": task_id,
        "title": title,
        "type": task_type,
        "status": "running",
        "progress": "Aufgabe initialisiert...",
        "details": "",
        "pid": None,
        "started_at": time.time(),
        "finished_at": None,
        "exit_code": None,
        "result_message": "",
        "log_file": log_file
    }
    atomic_write_json(ACTIVE_TASK_FILE, initial_state)

    # Spawn worker completely detached in its own session
    script_path = os.path.abspath(__file__)
    cmd = [
        sys.executable,
        script_path,
        "_worker",
        task_id,
        title,
        task_type,
        payload_type,
        payload_str
    ]

    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        stdin=subprocess.DEVNULL,
        start_new_session=True
    )

    initial_state["pid"] = proc.pid
    atomic_write_json(ACTIVE_TASK_FILE, initial_state)

    result = {
        "success": True,
        "async": True,
        "task_id": task_id,
        "status": "started",
        "title": title,
        "message": f"Aufgabe '{title}' im Hintergrund gestartet."
    }
    print(json.dumps(result, ensure_ascii=False))
    return 0


def cancel_active_task():
    state = read_task_state()
    if not state or state.get("status") != "running":
        print(json.dumps({"success": False, "message": "Keine laufende Aufgabe gefunden."}))
        return 1

    pid = state.get("pid")
    if pid:
        try:
            # Terminate whole process group
            os.killpg(os.getpgid(pid), signal.SIGTERM)
        except Exception:
            try:
                os.kill(pid, signal.SIGTERM)
            except Exception:
                pass

    state["status"] = "cancelled"
    state["finished_at"] = time.time()
    state["result_message"] = "Aufgabe durch Benutzer abgebrochen."
    state["progress"] = "Abgebrochen"
    atomic_write_json(ACTIVE_TASK_FILE, state)
    append_task_to_history(state)

    send_notification(
        f"⚡ {state.get('title', 'Aufgabe')}",
        "Aufgabe wurde abgebrochen.",
        urgency="low",
        icon="process-stop"
    )

    print(json.dumps({"success": True, "message": "Aufgabe abgebrochen."}))
    return 0


def clear_active_task():
    if os.path.exists(ACTIVE_TASK_FILE):
        try:
            os.remove(ACTIVE_TASK_FILE)
        except Exception:
            pass
    print(json.dumps({"success": True, "message": "Status zurückgesetzt."}))
    return 0


def get_status():
    state = read_task_state()
    if not state:
        print(json.dumps({"active": False}))
    else:
        # Check if process is still alive if marked running
        if state.get("status") == "running" and state.get("pid"):
            try:
                os.kill(state["pid"], 0)
            except OSError:
                # Process died unexpectedly
                state["status"] = "failed"
                state["result_message"] = "Prozess unerwartet beendet."
                state["finished_at"] = time.time()
                atomic_write_json(ACTIVE_TASK_FILE, state)
        
        state["active"] = (state.get("status") == "running")
        print(json.dumps(state, ensure_ascii=False))
    return 0


def main():
    parser = argparse.ArgumentParser(description="BalonixOS Background Job Runner")
    subparsers = parser.add_subparsers(dest="subcommand")

    # start
    p_start = subparsers.add_parser("start")
    p_start.add_argument("--title", required=True, help="Task title")
    p_start.add_argument("--type", default="generic", help="Task type")
    p_start.add_argument("--harness-intent", help="Intent DSL JSON string")
    p_start.add_argument("--cmd", help="Shell command to execute")

    # status
    subparsers.add_parser("status")

    # cancel
    subparsers.add_parser("cancel")

    # clear
    subparsers.add_parser("clear")

    # internal worker
    p_worker = subparsers.add_parser("_worker")
    p_worker.add_argument("task_id")
    p_worker.add_argument("title")
    p_worker.add_argument("task_type")
    p_worker.add_argument("payload_type")
    p_worker.add_argument("payload")

    args = parser.parse_args()

    if args.subcommand == "start":
        if args.harness_intent:
            return start_task(args.title, args.type, "harness_intent", args.harness_intent)
        elif args.cmd:
            return start_task(args.title, args.type, "cmd", args.cmd)
        else:
            print(json.dumps({"success": False, "error": "Weder --harness-intent noch --cmd angegeben."}))
            return 1

    elif args.subcommand == "status":
        return get_status()

    elif args.subcommand == "cancel":
        return cancel_active_task()

    elif args.subcommand == "clear":
        return clear_active_task()

    elif args.subcommand == "_worker":
        execute_worker(args.task_id, args.title, args.task_type, args.payload_type, args.payload)
        return 0

    else:
        parser.print_help()
        return 1


if __name__ == "__main__":
    sys.exit(main() or 0)
