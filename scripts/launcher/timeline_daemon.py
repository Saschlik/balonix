#!/usr/bin/env python3
"""
BalonixOS Desktop Activity Timeline Daemon & Query Tool
Listens to Niri Compositor event stream (niri msg --json event-stream)
and tracks window lifecycles (opened, focused, closed) with timestamps.
Saves a rolling ring-buffer in ~/.cache/balonix/timeline_history.json.
"""

import sys
import os
import json
import time
import subprocess
import signal
from datetime import datetime

CACHE_DIR = os.path.expanduser("~/.cache/balonix")
CACHE_FILE = os.path.join(CACHE_DIR, "timeline_history.json")
MAX_EVENTS = 120
IGNORED_SHELL_APPS = frozenset({
    "org.quickshell", "quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell", "unbekannt", ""
})
CO_OCCURRENCE_INTERVAL_SEC = 60
_LAST_GRAPH_SIGNATURE = None
_LAST_GRAPH_RECORDED_AT = 0.0


def _load_project_graph_module():
    """Import `balonix_project_graph` lazily from `scripts/desktop_apps/`."""
    graph_dir = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "desktop_apps"))
    if graph_dir not in sys.path:
        sys.path.insert(0, graph_dir)
    import balonix_project_graph
    return balonix_project_graph


def _extract_project_cwd(pid: int | None) -> str | None:
    """Resolve process working directory if it points to a concrete user project folder."""
    if not pid:
        return None
    home = os.path.expanduser("~")
    try:
        cwd = os.readlink(f"/proc/{pid}/cwd")
    except OSError:
        return None
    if not cwd.startswith(home + "/"):
        return None
    rel = cwd[len(home) + 1 :]
    # Skip top-level hidden/vault dirs or bare $HOME
    if not rel or rel.startswith("."):
        return None
    return cwd


def maybe_record_workspace_co_occurrence(active_windows: dict, force: bool = False) -> None:
    """Feed co-occurring Niri windows and project folders into Project-Graph (throttled)."""
    global _LAST_GRAPH_SIGNATURE, _LAST_GRAPH_RECORDED_AT
    now = time.time()
    if not force and (now - _LAST_GRAPH_RECORDED_AT) < CO_OCCURRENCE_INTERVAL_SEC:
        return

    items: list[str] = []
    seen = set()
    for info in active_windows.values():
        app_id = str(info.get("app_id") or "").strip()
        if app_id in IGNORED_SHELL_APPS:
            continue
        if app_id not in seen:
            seen.add(app_id)
            items.append(app_id)
        proj = _extract_project_cwd(info.get("pid"))
        if proj and proj not in seen:
            seen.add(proj)
            items.append(proj)

    if len(items) < 2:
        return
    sig = tuple(sorted(items))
    if not force and sig == _LAST_GRAPH_SIGNATURE and (now - _LAST_GRAPH_RECORDED_AT) < 300:
        return

    try:
        pg = _load_project_graph_module()
        conn = pg.get_db_connection(pg.get_db_path())
        try:
            pg.record_co_occurrence(conn, items, relation="co_occurs")
        finally:
            conn.close()
        _LAST_GRAPH_SIGNATURE = sig
        _LAST_GRAPH_RECORDED_AT = now
    except Exception:
        pass


def get_proactive_staging_suggestion() -> dict:
    """Suggest missing co-occurring tools/files for the currently focused Niri workspace."""
    focused_app = ""
    focused_project = None
    open_apps = set()
    try:
        win_raw = subprocess.run(["niri", "msg", "-j", "focused-window"], capture_output=True, text=True, timeout=1.5)
        if win_raw.returncode == 0 and win_raw.stdout.strip():
            fw = json.loads(win_raw.stdout)
            focused_app = str(fw.get("app_id") or "")
            focused_project = _extract_project_cwd(fw.get("pid"))
        all_raw = subprocess.run(["niri", "msg", "-j", "windows"], capture_output=True, text=True, timeout=1.5)
        if all_raw.returncode == 0 and all_raw.stdout.strip():
            for w in json.loads(all_raw.stdout):
                aid = str(w.get("app_id") or "").lower()
                if aid:
                    open_apps.add(aid)
    except Exception:
        pass

    target = focused_project or focused_app
    if not target:
        return {"target": None, "suggestions": [], "layout_recommendation": {}}

    try:
        pg = _load_project_graph_module()
        conn = pg.get_db_connection(pg.get_db_path())
        try:
            bundle = pg.get_workspace_bundle(conn, target)
        finally:
            conn.close()
    except Exception:
        return {"target": target, "suggestions": [], "layout_recommendation": {}}

    suggestions = []
    for item in (bundle.get("related_files") or []) + (bundle.get("related_apps") or []):
        ident = str(item.get("identifier") or "")
        if not ident:
            continue
        if item.get("node_type") == "app" and any(ident.lower() in oa for oa in open_apps):
            continue
        suggestions.append(item)
    return {
        "target": target,
        "suggestions": suggestions[:5],
        "layout_recommendation": bundle.get("layout_recommendation") or {},
    }

def ensure_cache_dir():
    os.makedirs(CACHE_DIR, exist_ok=True)

def load_history() -> dict:
    if os.path.exists(CACHE_FILE):
        try:
            with open(CACHE_FILE, "r", encoding="utf-8") as f:
                return json.load(f)
        except Exception:
            pass
    return {"events": [], "closed_windows": [], "active_windows": {}}

def get_boot_id() -> str:
    try:
        with open("/proc/sys/kernel/random/boot_id", "r") as f:
            return f.read().strip()
    except Exception:
        return ""

def save_history(data: dict):
    ensure_cache_dir()
    if "boot_id" not in data:
        data["boot_id"] = get_boot_id()
    tmp_file = CACHE_FILE + ".tmp"
    try:
        with open(tmp_file, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False, indent=2)
        os.replace(tmp_file, CACHE_FILE)
    except Exception:
        pass

def parse_systemd_recent_stopped() -> list:
    results = []
    try:
        cmd = ["journalctl", "--user", "--grep=Stopped app-", "-n", "10", "--no-pager", "-o", "json"]
        p = subprocess.run(cmd, capture_output=True, text=True, timeout=1.5)
        if p.returncode == 0 and p.stdout.strip():
            for line in p.stdout.strip().split("\n"):
                if not line.strip():
                    continue
                try:
                    entry = json.loads(line)
                    msg = entry.get("MESSAGE", "")
                    unit = entry.get("UNIT", "") or entry.get("_SYSTEMD_UNIT", "")
                    ts_usec = int(entry.get("__REALTIME_TIMESTAMP", 0))
                    dt = datetime.fromtimestamp(ts_usec / 1000000.0) if ts_usec else datetime.now()
                    
                    app_name = "unbekannt"
                    if "app-" in msg:
                        parts = msg.split("app-", 1)[1].split(".scope")[0]
                        parts = parts.replace("niri-", "")
                        app_name = parts.rsplit("-", 1)[0]
                    results.append({
                        "event": "closed",
                        "app_id": app_name,
                        "title": f"Systemd Scope {unit}",
                        "timestamp": dt.timestamp(),
                        "time_str": dt.strftime("%H:%M:%S"),
                        "ago_minutes": max(0, int((time.time() - dt.timestamp()) / 60))
                    })
                except Exception:
                    continue
    except Exception:
        pass
    return results

def get_timeline_context(max_items: int = 8) -> str:
    hist = load_history()
    closed = hist.get("closed_windows", [])
    now = time.time()
    
    if not closed:
        closed = parse_systemd_recent_stopped()

    lines = []
    if closed:
        lines.append("ZULETZT GESCHLOSSENE PROGRAMME & FENSTER:")
        sorted_closed = sorted(closed, key=lambda x: x.get("timestamp", 0), reverse=True)[:max_items]
        for c in sorted_closed:
            diff_sec = int(now - c.get("timestamp", now))
            mins = diff_sec // 60
            if mins <= 0:
                rel_time = f"gerade eben ({c.get('time_str', '')})"
            elif mins == 1:
                rel_time = f"vor 1 Minute ({c.get('time_str', '')})"
            else:
                rel_time = f"vor {mins} Minuten ({c.get('time_str', '')})"
            
            title = c.get("title", "")
            app = c.get("app_id", "App")
            if title and title != app and not title.startswith("Systemd Scope"):
                lines.append(f"• {app} (Titel: „{title}“) – {rel_time}")
            else:
                lines.append(f"• {app} – {rel_time}")

    events = hist.get("events", [])
    recent_focus = [e for e in events if e.get("event") == "focus"]
    if recent_focus:
        lines.append("\nZULETZT AKTIVE ANWENDUNGEN:")
        for f in recent_focus[-5:]:
            title = f.get("title", "")
            app = f.get("app_id", "App")
            lines.append(f"• {app} („{title}“) – {f.get('time_str')}")

    return "\n".join(lines)

def extract_cmdline_for_pid(pid: int | None) -> list:
    if not pid or not os.path.exists(f"/proc/{pid}/cmdline"):
        return []
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            return [arg for arg in f.read().decode("latin1", errors="ignore").split("\0") if arg]
    except Exception:
        return []

def run_daemon():
    print("Starting BalonixOS Timeline Daemon (unbuffered)...")
    hist = load_history()
    active_windows = hist.get("active_windows", {})
    closed_windows = hist.get("closed_windows", [])
    events = hist.get("events", [])

    curr_boot_id = get_boot_id()
    prev_boot_id = hist.get("boot_id")

    # Erkennt Neustart / Reboot: Falls boot_id abweicht, vorherige aktive Fenster zur Wiederherstellung bereitstellen
    if prev_boot_id and curr_boot_id and prev_boot_id != curr_boot_id:
        prev_active = hist.get("active_windows", {})
        if prev_active:
            pending_file = os.path.join(CACHE_DIR, "reboot_pending_restore.json")
            try:
                with open(pending_file, "w", encoding="utf-8") as f:
                    json.dump({
                        "boot_id": curr_boot_id,
                        "windows": list(prev_active.values())
                    }, f, ensure_ascii=False, indent=2)
            except Exception:
                pass
        active_windows = {}

    if not closed_windows:
        init_closed = parse_systemd_recent_stopped()
        closed_windows.extend(init_closed[:15])

    def handle_sig(sig, frame):
        save_history({
            "boot_id": curr_boot_id,
            "events": events[-MAX_EVENTS:],
            "closed_windows": closed_windows[-MAX_EVENTS:],
            "active_windows": active_windows
        })
        sys.exit(0)

    signal.signal(signal.SIGINT, handle_sig)
    signal.signal(signal.SIGTERM, handle_sig)

    while True:
        try:
            proc = subprocess.Popen(
                ["niri", "msg", "--json", "event-stream"],
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                text=True,
                bufsize=1
            )

            for line in iter(proc.stdout.readline, ""):
                if not line.strip():
                    continue
                try:
                    payload = json.loads(line)
                except Exception:
                    continue

                now = time.time()
                now_str = datetime.now().strftime("%H:%M:%S")

                # 1. Snapshot update
                if "WindowsChanged" in payload:
                    current_wins = payload["WindowsChanged"].get("windows", [])
                    current_ids = set()
                    changed = False

                    for w in current_wins:
                        wid = str(w.get("id"))
                        current_ids.add(wid)
                        app_id = w.get("app_id") or "unbekannt"
                        title = w.get("title") or ""
                        w_pid = w.get("pid")

                        if wid not in active_windows:
                            cmdline = extract_cmdline_for_pid(w_pid)
                            win_info = {
                                "id": wid,
                                "app_id": app_id,
                                "title": title,
                                "pid": w_pid,
                                "cmdline": cmdline,
                                "opened_at": now,
                                "opened_str": now_str,
                            }
                            active_windows[wid] = win_info
                            events.append({
                                "event": "opened",
                                "id": wid,
                                "app_id": app_id,
                                "title": title,
                                "timestamp": now,
                                "time_str": now_str
                            })
                            changed = True
                        else:
                            if not active_windows[wid].get("cmdline"):
                                cmdline = extract_cmdline_for_pid(w_pid)
                                if cmdline:
                                    active_windows[wid]["cmdline"] = cmdline
                                    changed = True
                            if app_id != active_windows[wid].get("app_id"):
                                active_windows[wid]["app_id"] = app_id
                                changed = True
                            if title and title != active_windows[wid].get("title"):
                                active_windows[wid]["title"] = title
                                changed = True

                    # Detect closed from set difference
                    closed_ids = [wid for wid in list(active_windows.keys()) if wid not in current_ids]
                    for cid in closed_ids:
                        changed = True
                        old_info = active_windows.pop(cid)
                        app_name = old_info.get("app_id", "")
                        if app_name in ["org.quickshell", "quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell"]:
                            continue
                        open_dur = int(now - old_info.get("opened_at", now))
                        closed_entry = {
                            "event": "closed",
                            "id": cid,
                            "app_id": app_name,
                            "title": old_info.get("title"),
                            "pid": old_info.get("pid"),
                            "cmdline": old_info.get("cmdline") or [],
                            "timestamp": now,
                            "time_str": now_str,
                            "open_duration_sec": open_dur
                        }
                        closed_windows.append(closed_entry)
                        events.append(closed_entry)

                    if changed:
                        save_history({
                            "events": events[-MAX_EVENTS:],
                            "closed_windows": closed_windows[-MAX_EVENTS:],
                            "active_windows": active_windows
                        })
                        maybe_record_workspace_co_occurrence(active_windows)

                # 2. Window opened or changed
                elif "WindowOpenedOrChanged" in payload:
                    w = payload["WindowOpenedOrChanged"].get("window", {})
                    wid = str(w.get("id"))
                    app_id = w.get("app_id") or "unbekannt"
                    title = w.get("title") or ""
                    w_pid = w.get("pid")
                    changed = False

                    if wid not in active_windows:
                        cmdline = extract_cmdline_for_pid(w_pid)
                        active_windows[wid] = {
                            "id": wid,
                            "app_id": app_id,
                            "title": title,
                            "pid": w_pid,
                            "cmdline": cmdline,
                            "opened_at": now,
                            "opened_str": now_str,
                        }
                        events.append({
                            "event": "opened",
                            "id": wid,
                            "app_id": app_id,
                            "title": title,
                            "timestamp": now,
                            "time_str": now_str
                        })
                        changed = True
                    else:
                        if active_windows[wid].get("title") != title:
                            active_windows[wid]["title"] = title
                            changed = True
                        if active_windows[wid].get("app_id") != app_id:
                            active_windows[wid]["app_id"] = app_id
                            changed = True
                        if not active_windows[wid].get("cmdline"):
                            cmdline = extract_cmdline_for_pid(w_pid)
                            if cmdline:
                                active_windows[wid]["cmdline"] = cmdline
                                changed = True

                    if changed:
                        save_history({
                            "events": events[-MAX_EVENTS:],
                            "closed_windows": closed_windows[-MAX_EVENTS:],
                            "active_windows": active_windows
                        })
                        maybe_record_workspace_co_occurrence(active_windows)

                # 3. Direct window closed event
                elif "WindowClosed" in payload:
                    cid = str(payload["WindowClosed"].get("id"))
                    if cid in active_windows:
                        old_info = active_windows.pop(cid)
                        app_name = old_info.get("app_id", "")
                        if app_name not in ["org.quickshell", "quickshell", "ags", "balonix-shell", "io.Astal.balonix-shell"]:
                            open_dur = int(now - old_info.get("opened_at", now))
                            closed_entry = {
                                "event": "closed",
                                "id": cid,
                                "app_id": app_name,
                                "title": old_info.get("title"),
                                "pid": old_info.get("pid"),
                                "cmdline": old_info.get("cmdline") or [],
                                "timestamp": now,
                                "time_str": now_str,
                                "open_duration_sec": open_dur
                            }
                            closed_windows.append(closed_entry)
                            events.append(closed_entry)

                        save_history({
                            "events": events[-MAX_EVENTS:],
                            "closed_windows": closed_windows[-MAX_EVENTS:],
                            "active_windows": active_windows
                        })

                # 4. Focus changed
                elif "WindowFocusChanged" in payload:
                    fid = payload["WindowFocusChanged"].get("id")
                    if fid is not None:
                        wid = str(fid)
                        if wid in active_windows:
                            events.append({
                                "event": "focus",
                                "id": wid,
                                "app_id": active_windows[wid].get("app_id"),
                                "title": active_windows[wid].get("title"),
                                "timestamp": now,
                                "time_str": now_str
                            })

            proc.wait()
        except Exception:
            time.sleep(2)

if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "query":
        print(get_timeline_context())
    elif len(sys.argv) > 1 and sys.argv[1] in ("stage", "suggest"):
        print(json.dumps(get_proactive_staging_suggestion(), ensure_ascii=False, indent=2))
    else:
        run_daemon()
