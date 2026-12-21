#!/usr/bin/env python3
"""Balonix Launcher Bridge — CLI & orchestration entrypoint."""

from __future__ import annotations

import glob
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time
import urllib.parse

_HERE = os.path.dirname(os.path.abspath(__file__))
if _HERE not in sys.path:
    sys.path.insert(0, _HERE)

from bridge.desktop_index import (  # noqa: E402
    build_desktop_map,
    get_all_desktop_entries,
    get_app_icon_url,
    get_icon_index,
    is_safe_desktop_path,
    parse_desktop_file,
    resolve_icon_path,
)
from bridge.math_eval import _eval_ast, convert_units, try_eval_math  # noqa: E402
from bridge.system_actions import get_file_search_results, get_system_actions  # noqa: E402

REPO_DIR = os.environ.get("BALONIX_REPO") or os.path.expanduser("~/balonixOS")
ASTAL_IPC = os.path.join(REPO_DIR, "configs/astal/astal-ipc.sh")


def find_pop_launcher():
    """Locates the pop-launcher binary if available."""
    pop_launcher = os.environ.get("POP_LAUNCHER")
    if pop_launcher:
        return pop_launcher
    pop_launcher = shutil.which("pop-launcher")
    if pop_launcher:
        return pop_launcher
    matches = glob.glob("/nix/store/*-pop-launcher-*/bin/pop-launcher")
    if matches:
        return matches[0]
    return None


def query_pop_launcher(pop_launcher, query):
    """Runs a query through pop-launcher plugin daemon."""
    results = []
    try:
        proc = subprocess.Popen(
            [pop_launcher],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        proc.stdin.write(json.dumps({"Search": query}) + "\n")
        proc.stdin.flush()

        while True:
            line = proc.stdout.readline()
            if not line:
                break
            data = json.loads(line)
            if "Update" in data:
                results = data["Update"]
                break
            if "Close" in data:
                break

        proc.stdin.close()
        try:
            proc.wait(timeout=1.0)
        except subprocess.TimeoutExpired:
            proc.terminate()
            proc.wait()
    except Exception:
        pass
    return results


def search(query):
    """Executes a search query over local desktop entries, math/unit evaluations, system actions, and files."""
    if not query:
        return get_all_desktop_entries()

    prefix_results = []

    math_items = try_eval_math(query)
    if math_items:
        prefix_results.extend(math_items)

    sys_items = get_system_actions(query, repo_dir=REPO_DIR)
    if sys_items:
        prefix_results.extend(sys_items)

    if query.strip().lower().startswith(("wiki:", "wiki ", "wikipedia:", "wikipedia ")):
        clean_w = re.sub(r"^(wiki:|wiki\s+|wikipedia:|wikipedia\s+)", "", query.strip(), flags=re.I).strip()
        if clean_w:
            return prefix_results + [{
                "id": -3,
                "name": f"Auf Wikipedia nachschlagen: „{clean_w}“",
                "description": "Enzyklopädie-Zusammenfassung mit Quellenlink abrufen (CC BY-SA 4.0)",
                "exec": f"wiki:{clean_w}",
                "icon": "📖",
                "category": "Knowledge",
            }]

    if query.strip().startswith(("/", "~", "file:", "find:")):
        return prefix_results + get_file_search_results(query, max_results=12)

    q = query.strip().lower()
    local_matches = []
    for entry in get_all_desktop_entries():
        name_l = entry["name"].lower()
        gen_l = entry.get("generic_name", "").lower()
        key_l = entry.get("keywords", "").lower()
        file_l = os.path.basename(entry["file"]).lower()
        comment_l = entry.get("description", "").lower()
        exec_l = entry.get("exec", "").lower()

        score = 0
        if name_l == q:
            score = 100
        elif name_l.startswith(q):
            score = 80
        elif q in name_l:
            score = 60
        elif gen_l and q in gen_l:
            score = 55
        elif q in file_l:
            score = 50
        elif key_l and q in key_l:
            score = 40
        elif q in comment_l:
            score = 30
        elif q in exec_l:
            score = 20

        if score > 0:
            local_matches.append((score, entry))

    local_matches.sort(key=lambda x: x[0], reverse=True)
    results = prefix_results + [item[1] for item in local_matches]

    if len(q) >= 2:
        results.extend(get_file_search_results(query, max_results=6))

        clean_q = query.strip()
        encoded = urllib.parse.quote_plus(clean_q)
        results.append({
            "id": -2,
            "name": f"Frage Balo: „{clean_q}“",
            "description": "Mit lokaler Balo KI beantworten oder Befehl ausführen",
            "exec": f"ai:{clean_q}",
            "icon": "✨",
            "category": "AI",
            "prompt": clean_q,
        })
        results.append({
            "id": -3,
            "name": f"Auf Wikipedia nachschlagen: „{clean_q}“",
            "description": "Enzyklopädie-Zusammenfassung mit Quellenlink abrufen (CC BY-SA 4.0)",
            "exec": f"wiki:{clean_q}",
            "icon": "📖",
            "category": "Knowledge",
        })
        results.append({
            "id": -1,
            "name": f"Suche im Web nach „{clean_q}“",
            "description": "Im Standard-Webbrowser öffnen",
            "exec": f"cmd:xdg-open https://www.google.com/search?q={encoded}",
            "icon": "🌐",
            "category": "Web",
        })

    return results


def activate(arg):
    """Launches an application, executes copy action, opens files, or runs custom shell command cleanly."""
    if not arg:
        print("launched")
        return

    arg = arg.strip('"\'')

    try:
        if arg.startswith("ai:"):
            prompt = arg[3:].strip()
            subprocess.Popen(["bash", ASTAL_IPC, "ask", prompt], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print("launched")
            return

        if arg.startswith("wiki:"):
            term = arg[5:].strip()
            subprocess.Popen(["bash", ASTAL_IPC, "ask", f"wiki {term}"], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print("launched")
            return

        if arg.startswith("copy:"):
            val = arg[5:]
            subprocess.Popen(["wl-copy", "--", val])
            subprocess.Popen(["notify-send", "-a", "Balonix Launcher", "--", "In Zwischenablage kopiert", val])
            print("launched")
            return

        if arg.startswith("cmd:"):
            cmd = os.path.expanduser(arg[4:].strip())
            parts = shlex.split(cmd)
            if parts:
                allowed_binaries = [
                    "systemctl", "niri", "swaylock", "pkill", "xdg-open",
                    "wl-copy", "notify-send", "ghostty", "pwvucontrol",
                    "qpwgraph", "niri-canvas", "blueman-manager",
                ]
                base_bin = os.path.basename(parts[0])
                if base_bin in allowed_binaries:
                    subprocess.Popen(parts, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                else:
                    sys.stderr.write(f"[launcher-guard] Blocked unapproved cmd binary: {base_bin}\n")
            print("launched")
            return

        if arg.endswith(".desktop") and os.path.isfile(arg) and is_safe_desktop_path(arg):
            filename = os.path.basename(arg)
            is_clean_id = bool(re.match(r"^[a-zA-Z0-9_\-\.]+$", filename))
            info = parse_desktop_file(arg)
            exec_line = info.get("Exec", "")
            terminal = info.get("Terminal", "false").lower() == "true"
            exec_cmd = re.sub(r"\s+%[a-zA-Z]", "", exec_line).strip()

            if is_clean_id and not terminal:
                try:
                    subprocess.Popen(["uwsm", "app", "--", arg], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    print("launched")
                    sys.stdout.flush()
                    return
                except Exception:
                    pass

            if exec_cmd:
                try:
                    cmd_parts = shlex.split(exec_cmd)
                    full_cmd = (["uwsm", "app", "--", "ghostty", "-e"] + cmd_parts) if terminal else (["uwsm", "app", "--"] + cmd_parts)
                    try:
                        subprocess.Popen(full_cmd, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    except Exception:
                        direct_cmd = (["ghostty", "-e"] + cmd_parts) if terminal else cmd_parts
                        subprocess.Popen(direct_cmd, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                except Exception as e:
                    print(f"Failed to launch via exec_cmd: {e}", file=sys.stderr)
                print("launched")
                sys.stdout.flush()
                return

        expanded_arg = os.path.expanduser(arg)
        if os.path.exists(expanded_arg) and not expanded_arg.endswith(".desktop"):
            subprocess.Popen(["xdg-open", expanded_arg], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print("launched")
            return

        if arg.startswith("/") and os.path.isfile(arg) and is_safe_desktop_path(arg):
            info = parse_desktop_file(arg)
            exec_line = info.get("Exec", "")
            if exec_line:
                exec_cmd = re.sub(r"\s+%[a-zA-Z]", "", exec_line).strip()
                try:
                    cmd_parts = shlex.split(exec_cmd)
                    try:
                        subprocess.Popen(["uwsm", "app", "--"] + cmd_parts, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                    except Exception:
                        subprocess.Popen(cmd_parts, start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                except Exception:
                    pass
                print("launched")
                sys.stdout.flush()
                return

        if shutil.which(arg):
            try:
                subprocess.Popen(["uwsm", "app", "--", arg], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except Exception:
                subprocess.Popen([arg], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            print("launched")
            sys.stdout.flush()
            return

        pop_launcher = find_pop_launcher()
        if arg.isdigit() and pop_launcher:
            try:
                proc = subprocess.Popen(
                    [pop_launcher],
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    text=True,
                )
                proc.stdin.write(json.dumps({"Activate": int(arg)}) + "\n")
                proc.stdin.flush()
                proc.stdin.close()
                try:
                    proc.wait(timeout=1.0)
                except subprocess.TimeoutExpired:
                    proc.terminate()
                    proc.wait()
            except Exception:
                pass
            time.sleep(0.1)
    finally:
        print("launched")
        sys.stdout.flush()


def status():
    """Checks if a persistent pop-launcher daemon PID is running."""
    cache_dir = os.path.expanduser("~/.cache/pop-launcher")
    pid_file = os.path.join(cache_dir, "pid")
    if os.path.isfile(pid_file):
        try:
            with open(pid_file, "r") as fh:
                pid = int(fh.read().strip())
            os.kill(pid, 0)
            print("running")
            return
        except Exception:
            pass
    print("stopped")


def main():
    if len(sys.argv) < 2:
        print("Usage: launcher_bridge.py {search|activate|status|resolve-icon} [args...]", file=sys.stderr)
        sys.exit(1)

    action = sys.argv[1]

    if action == "search":
        query = sys.argv[2] if len(sys.argv) > 2 else ""
        print(json.dumps(search(query)))
    elif action == "activate":
        arg = sys.argv[2] if len(sys.argv) > 2 else ""
        activate(arg)
    elif action == "status":
        status()
    elif action == "resolve-icon":
        arg = sys.argv[2] if len(sys.argv) > 2 else ""
        print(get_app_icon_url(arg))
    else:
        print(f"Unknown action: {action}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
