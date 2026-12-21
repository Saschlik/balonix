#!/usr/bin/env python3
"""
BalonixOS — Calendar Sync Engine
Syncs external calendar feeds (Google Calendar, Nextcloud, iCloud, Outlook via iCal / WebCal / CalDAV export URLs)
into ~/.config/balonix/calendar_events.json while preserving local user-created events.
"""

import sys
import os
import json
import urllib.request
import urllib.error
import re
from datetime import datetime
from pathlib import Path

HOME_DIR = os.path.expanduser("~")
CONFIG_DIR = os.path.join(HOME_DIR, ".config", "balonix")
CALENDAR_EVENTS_FILE = os.path.join(CONFIG_DIR, "calendar_events.json")


def parse_ical_date(dt_str):
    """
    Parses iCal date/datetime strings:
    - 20261007T150000Z
    - 20261007T150000
    - 20261007 (All day)
    Returns (date_str: "YYYY-MM-DD", time_str: "HH:MM")
    """
    dt_str = dt_str.strip()
    if ":" in dt_str:
        dt_str = dt_str.split(":")[-1]

    if len(dt_str) == 8 and dt_str.isdigit():
        y = dt_str[0:4]
        m = dt_str[4:6]
        d = dt_str[6:8]
        return f"{y}-{m}-{d}", "00:00"

    m = re.match(r"^(\d{4})(\d{2})(\d{2})T(\d{2})(\d{2})", dt_str)
    if m:
        y, mo, d, h, mi = m.groups()
        return f"{y}-{mo}-{d}", f"{h}:{mi}"

    return None, None


def unescape_ical_text(text):
    """Unescape iCal special characters."""
    return text.replace(r"\,", ",").replace(r"\;", ";").replace(r"\n", " ").replace(r"\\", "\\").strip()


def parse_ics_content(ics_text, feed_name="External", default_color="primary"):
    """
    Lightweight, robust RFC 5545 iCalendar (ICS) parser without external dependencies.
    """
    lines = []
    for raw_line in ics_text.splitlines():
        if raw_line.startswith((" ", "\t")) and lines:
            lines[-1] += raw_line[1:]
        else:
            lines.append(raw_line)

    events = []
    in_event = False
    cur_event = {}

    for line in lines:
        line = line.strip()
        if not line:
            continue

        if line == "BEGIN:VEVENT":
            in_event = True
            cur_event = {}
            continue
        elif line == "END:VEVENT":
            if in_event and "date" in cur_event and cur_event.get("title"):
                events.append(cur_event)
            in_event = False
            continue

        if not in_event:
            continue

        if ":" in line:
            prop_part, val_part = line.split(":", 1)
            prop_name = prop_part.split(";")[0].upper()

            if prop_name == "SUMMARY":
                cur_event["title"] = unescape_ical_text(val_part)
            elif prop_name == "UID":
                cur_event["id"] = f"sync_{val_part.strip()}"
            elif prop_name == "DTSTART":
                d_str, t_str = parse_ical_date(val_part)
                if d_str:
                    cur_event["date"] = d_str
                    cur_event["startTime"] = t_str
            elif prop_name == "DTEND":
                d_str, t_str = parse_ical_date(val_part)
                if d_str:
                    cur_event["endTime"] = t_str
            elif prop_name == "DESCRIPTION":
                cur_event["description"] = unescape_ical_text(val_part)

    processed = []
    for ev in events:
        if not ev.get("id"):
            ev["id"] = f"sync_{abs(hash(ev.get('title', '') + ev.get('date', '')))}"
        if not ev.get("endTime"):
            ev["endTime"] = ev.get("startTime", "00:00")
        ev["color"] = default_color
        ev["source"] = feed_name
        ev["isSynced"] = True
        processed.append(ev)

    return processed


def fetch_url(url, timeout=10, auth_user="", auth_token=""):
    """Fetch calendar contents over HTTP(S), CalDAV (.ics/?export), webcal://, or local file."""
    if url.startswith("webcal://"):
        url = "https://" + url[len("webcal://"):]
    elif url.startswith("http://") or url.startswith("https://"):
        pass
    else:
        p = Path(os.path.expanduser(url)).resolve()
        p_str = str(p)
        if not p_str.endswith(".ics"):
            raise ValueError(f"Lokale Kalenderdateien müssen mit .ics enden: {url}")
        sensitive_paths = ["/run/agenix", "level0-secrets", "/etc/ssh", "/etc/shadow", ".ssh", ".gnupg", ".aws"]
        if any(sens in p_str for sens in sensitive_paths):
            raise ValueError(f"Zugriff auf geschützten Pfad blockiert: {url}")
        if p.exists() and p.is_file():
            return p.read_text(encoding="utf-8", errors="ignore")
        raise ValueError(f"Ungültige URL oder lokaler Pfad: {url}")

    headers = {"User-Agent": "BalonixOS-Calendar-Sync/2.0 (Linux; x86_64)"}
    if auth_user and auth_token:
        import base64
        cred = base64.b64encode(f"{auth_user}:{auth_token}".encode("utf-8")).decode("ascii")
        headers["Authorization"] = f"Basic {cred}"
    elif auth_token:
        headers["Authorization"] = f"Bearer {auth_token}"

    req = urllib.request.Request(url, headers=headers)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read().decode("utf-8", errors="ignore")


def _load_source_auth(source_id):
    runtime_dir = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    sec_file = os.path.join(runtime_dir, "secrets", "balonix_accounts.json")
    if os.path.exists(sec_file):
        try:
            with open(sec_file, "r", encoding="utf-8") as f:
                data = json.load(f)
            return data.get(source_id, {})
        except Exception:
            pass
    return {}


def sync_all():
    """Reads configured sync sources and merges them into calendar_events.json + syncs Notes Vault."""
    os.makedirs(CONFIG_DIR, exist_ok=True)
    cal_data = {"settings": {}, "events": []}

    if os.path.exists(CALENDAR_EVENTS_FILE):
        try:
            with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                cal_data = json.load(f)
        except Exception as e:
            print(f"[CalendarSync] Error loading events file: {e}", file=sys.stderr)
            cal_data = {"settings": {}, "events": []}

    if "settings" not in cal_data or not isinstance(cal_data["settings"], dict):
        cal_data["settings"] = {}
    if "events" not in cal_data or not isinstance(cal_data["events"], list):
        cal_data["events"] = []

    user_events = [ev for ev in cal_data["events"] if not ev.get("isSynced")]

    sources = cal_data["settings"].get("syncSources", [])
    synced_events = []
    errors = []

    for src in sources:
        if not src.get("enabled", True):
            continue
        sid = src.get("id", "")
        name = src.get("name", "Kalender-Sync")
        url = src.get("url", "").strip()
        color = src.get("color", "primary")
        provider = src.get("provider", "ical")

        if provider == "nothing" and not url:
            src["lastSync"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
            src["lastStatus"] = "Nothing Essential Vault synchronisiert"
            continue

        if not url:
            continue

        # Normalize Nextcloud / CalDAV calendar collection URLs that need ?export for ICS
        fetch_target = url
        if provider == "caldav" and not fetch_target.endswith(".ics") and "export" not in fetch_target:
            sep = "&" if "?" in fetch_target else "?"
            fetch_target = f"{fetch_target.rstrip('/')}/{sep}export"

        auth_info = _load_source_auth(sid) if src.get("hasAuth") else {}

        try:
            print(f"[CalendarSync] Synchronisiere Feed '{name}' ({provider}) von {url[:40]}...")
            ics_text = fetch_url(
                fetch_target,
                auth_user=auth_info.get("username", ""),
                auth_token=auth_info.get("token", ""),
            )
            parsed = parse_ics_content(ics_text, feed_name=name, default_color=color)
            synced_events.extend(parsed)
            src["lastSync"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
            src["lastStatus"] = f"{len(parsed)} Termine geladen"
        except Exception as e:
            err_msg = str(e)
            print(f"[CalendarSync] Fehler bei Feed '{name}': {err_msg}", file=sys.stderr)
            src["lastSync"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
            src["lastStatus"] = f"Fehler: {err_msg}"
            errors.append(f"{name}: {err_msg}")

    total_events = user_events + synced_events
    cal_data["events"] = total_events
    cal_data["settings"]["lastSyncRun"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")

    with open(CALENDAR_EVENTS_FILE, "w", encoding="utf-8") as f:
        json.dump(cal_data, f, indent=2, ensure_ascii=False)

    # Also sync Markdown Notes Vault
    notes_sync_res = {}
    try:
        balonix_root = "/etc/balonix" if os.path.isdir("/etc/balonix") else os.path.join(HOME_DIR, "balonixOS")
        sys.path.insert(0, os.path.join(balonix_root, "system", "llm-agent"))
        from balo_engine.domains.calendar_notes import CalendarNotesDomain
        notes_sync_res = CalendarNotesDomain.sync_notes_vault()
    except Exception:
        pass

    return {
        "status": "success" if not errors else "partial",
        "syncedEventsCount": len(synced_events),
        "userEventsCount": len(user_events),
        "totalEvents": len(total_events),
        "notesSync": notes_sync_res,
        "sources": sources,
        "errors": errors
    }


def add_source(name, url, color="primary", provider="ical"):
    """Add a new calendar sync source."""
    os.makedirs(CONFIG_DIR, exist_ok=True)
    cal_data = {"settings": {}, "events": []}
    if os.path.exists(CALENDAR_EVENTS_FILE):
        try:
            with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                cal_data = json.load(f)
        except Exception:
            pass

    if "settings" not in cal_data:
        cal_data["settings"] = {}
    if "syncSources" not in cal_data["settings"]:
        cal_data["settings"]["syncSources"] = []

    cal_data["settings"]["syncSources"].append({
        "id": f"src_{int(datetime.now().timestamp() * 1000)}",
        "provider": provider,
        "name": name,
        "url": url,
        "color": color,
        "enabled": True,
        "lastSync": None,
        "lastStatus": "Neu angelegt"
    })

    with open(CALENDAR_EVENTS_FILE, "w", encoding="utf-8") as f:
        json.dump(cal_data, f, indent=2, ensure_ascii=False)

    return sync_all()


def remove_source(source_id):
    """Remove a sync source and clean up its synced events."""
    if not os.path.exists(CALENDAR_EVENTS_FILE):
        return {"status": "error", "message": "No file"}

    with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
        cal_data = json.load(f)

    sources = cal_data.get("settings", {}).get("syncSources", [])
    removed_name = None
    new_sources = []
    for s in sources:
        if s.get("id") == source_id or s.get("name") == source_id:
            removed_name = s.get("name")
        else:
            new_sources.append(s)

    cal_data["settings"]["syncSources"] = new_sources
    if removed_name:
        cal_data["events"] = [ev for ev in cal_data.get("events", []) if ev.get("source") != removed_name]

    with open(CALENDAR_EVENTS_FILE, "w", encoding="utf-8") as f:
        json.dump(cal_data, f, indent=2, ensure_ascii=False)

    return {"status": "success", "remainingSources": len(new_sources)}


def main():
    if len(sys.argv) > 1:
        cmd = sys.argv[1]
        if cmd == "sync":
            res = sync_all()
            print(json.dumps(res, indent=2))
            return
        elif cmd == "add" and len(sys.argv) >= 4:
            name = sys.argv[2]
            url = sys.argv[3]
            color = sys.argv[4] if len(sys.argv) > 4 else "primary"
            res = add_source(name, url, color)
            print(json.dumps(res, indent=2))
            return
        elif cmd == "remove" and len(sys.argv) >= 3:
            sid = sys.argv[2]
            res = remove_source(sid)
            print(json.dumps(res, indent=2))
            return
        elif cmd == "list":
            if os.path.exists(CALENDAR_EVENTS_FILE):
                with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                    d = json.load(f)
                sources = d.get("settings", {}).get("syncSources", [])
                print(json.dumps(sources, indent=2))
                return
            print("[]")
            return

    res = sync_all()
    print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
