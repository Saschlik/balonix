#!/usr/bin/env python3
"""
BalonixOS — Unified Calendar, Notes & Account Sync Domain (Level 2/3 Bridge)
Provides bidirectional synchronization between:
- ~/.config/balonix/calendar_events.json (AGS/Astal Calendar & DND Automation)
- ~/.config/balonix/notes.json <-> ~/Notizen/*.md (Local Markdown Vault + Nothing Essential Space + Cloud Sync)
- Level 0 Secret Shield (/run/user/<uid>/secrets/balonix_accounts.json) for CalDAV / OAuth tokens
"""

import os
import sys
import re
import json
import time
import urllib.request
import urllib.error
from datetime import datetime, timedelta
from pathlib import Path
from typing import Dict, Any, List, Optional

HOME_DIR = os.path.expanduser("~")
BALONIX_DIR = "/etc/balonix" if os.path.isdir("/etc/balonix") else os.path.join(HOME_DIR, "balonixOS")
CONFIG_DIR = os.path.join(HOME_DIR, ".config", "balonix")
CALENDAR_EVENTS_FILE = os.path.join(CONFIG_DIR, "calendar_events.json")
NOTES_INDEX_FILE = os.path.join(CONFIG_DIR, "notes.json")
NOTES_VAULT_DIR = os.path.join(HOME_DIR, "Notizen")
ESSENTIAL_SYNC_DIR = os.path.join(NOTES_VAULT_DIR, "Nothing-Essential")

UID = os.getuid()
RUNTIME_DIR = os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{UID}")
SECRETS_RUNTIME_DIR = os.path.join(RUNTIME_DIR, "secrets")
ACCOUNTS_SECRET_FILE = os.path.join(SECRETS_RUNTIME_DIR, "balonix_accounts.json")


def _slugify(text: str) -> str:
    slug = re.sub(r"[^a-zA-Z0-9äöüÄÖÜß\-_]+", "-", text.strip().lower()).strip("-")
    return slug[:60] or f"notiz-{int(time.time())}"


class CalendarNotesDomain:
    """Unified engine for BalonixOS Calendar, Markdown Notes Vault, and External Sync."""

    # ── LEVEL 0 VOLATILE SECRET STORAGE FOR ACCOUNTS ───────────────────────

    @staticmethod
    def _save_account_secret(source_id: str, secret_payload: Dict[str, Any]) -> None:
        """Stores sensitive credentials in volatile RAM (/run/user/<uid>/secrets) with 0600 permissions."""
        try:
            os.makedirs(SECRETS_RUNTIME_DIR, mode=0o700, exist_ok=True)
            data = {}
            if os.path.exists(ACCOUNTS_SECRET_FILE):
                try:
                    with open(ACCOUNTS_SECRET_FILE, "r", encoding="utf-8") as f:
                        data = json.load(f)
                except Exception:
                    data = {}
            data[source_id] = secret_payload
            fd = os.open(ACCOUNTS_SECRET_FILE, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
            with os.fdopen(fd, "w", encoding="utf-8") as f:
                json.dump(data, f)
        except Exception as e:
            print(f"[CalendarNotesDomain] Secret storage warning: {e}", file=sys.stderr)

    @staticmethod
    def _load_account_secret(source_id: str) -> Dict[str, Any]:
        """Reads credentials from volatile RAM (/run/user/<uid>/secrets)."""
        if not os.path.exists(ACCOUNTS_SECRET_FILE):
            return {}
        try:
            with open(ACCOUNTS_SECRET_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
            return data.get(source_id, {})
        except Exception:
            return {}

    # ── CALENDAR ENGINE & EXTERNAL SYNC ────────────────────────────────────

    @classmethod
    def load_calendar_data(cls) -> Dict[str, Any]:
        try:
            os.makedirs(CONFIG_DIR, exist_ok=True)
        except OSError:
            pass
        default_data: Dict[str, Any] = {
            "settings": {
                "country": "Auto",
                "showWeekNumbers": True,
                "dndAutomationEnabled": True,
                "syncSources": [],
                "lastSyncRun": None,
            },
            "events": [],
        }
        if not os.path.exists(CALENDAR_EVENTS_FILE):
            return default_data
        try:
            with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                loaded = json.load(f)
            if isinstance(loaded, list):
                default_data["events"] = loaded
                return default_data
            if isinstance(loaded, dict):
                if "settings" not in loaded or not isinstance(loaded["settings"], dict):
                    loaded["settings"] = default_data["settings"]
                if "events" not in loaded or not isinstance(loaded["events"], list):
                    loaded["events"] = []
                if "syncSources" not in loaded["settings"]:
                    loaded["settings"]["syncSources"] = []
                return loaded
        except Exception:
            pass
        return default_data

    @classmethod
    def save_calendar_data(cls, data: Dict[str, Any]) -> None:
        os.makedirs(CONFIG_DIR, exist_ok=True)
        with open(CALENDAR_EVENTS_FILE, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2, ensure_ascii=False)

    @classmethod
    def add_event(
        cls,
        title: str,
        date_str: str,
        start_time: str = "12:00",
        end_time: str = "13:00",
        color: str = "primary",
        description: str = "",
        category: str = "Studio",
        location: str = "",
    ) -> Dict[str, Any]:
        """Adds a calendar event and returns the created object."""
        cal_data = cls.load_calendar_data()
        new_ev = {
            "id": f"ev_{int(time.time() * 1000)}",
            "title": title.strip(),
            "date": date_str.strip(),
            "startTime": start_time.strip() or "09:00",
            "endTime": end_time.strip() or "10:00",
            "color": color or "primary",
            "description": description.strip(),
            "category": category,
            "location": location.strip(),
            "isSynced": False,
        }
        cal_data["events"].append(new_ev)
        cls.save_calendar_data(cal_data)
        return new_ev

    @classmethod
    def update_event(cls, event_id: str, updates: Dict[str, Any]) -> bool:
        cal_data = cls.load_calendar_data()
        found = False
        for ev in cal_data["events"]:
            if str(ev.get("id")) == str(event_id):
                for k in ("title", "date", "startTime", "endTime", "color", "description", "category", "location"):
                    if k in updates and updates[k] is not None:
                        ev[k] = updates[k]
                found = True
                break
        if found:
            cls.save_calendar_data(cal_data)
        return found

    @classmethod
    def delete_event(cls, event_id: str) -> bool:
        cal_data = cls.load_calendar_data()
        before = len(cal_data["events"])
        cal_data["events"] = [e for e in cal_data["events"] if str(e.get("id")) != str(event_id)]
        if len(cal_data["events"]) != before:
            cls.save_calendar_data(cal_data)
            return True
        return False

    @classmethod
    def get_upcoming_events(cls, days: int = 14) -> List[Dict[str, Any]]:
        cal_data = cls.load_calendar_data()
        today_str = datetime.now().strftime("%Y-%m-%d")
        end_str = (datetime.now() + timedelta(days=days)).strftime("%Y-%m-%d")
        upcoming = []
        for ev in cal_data.get("events", []):
            d = ev.get("date", "")
            if today_str <= d <= end_str:
                upcoming.append(ev)
        upcoming.sort(key=lambda x: (x.get("date", ""), x.get("startTime", "00:00")))
        return upcoming

    @classmethod
    def connect_sync_source(
        cls,
        provider: str,
        name: str,
        url: str,
        color: str = "primary",
        username: str = "",
        password_or_token: str = "",
    ) -> Dict[str, Any]:
        """
        Connects a calendar/notes sync source (google, caldav, ical, nothing)
        and triggers an immediate sync.
        """
        cal_data = cls.load_calendar_data()
        source_id = f"src_{int(time.time() * 1000)}"

        if username or password_or_token:
            cls._save_account_secret(
                source_id,
                {
                    "provider": provider,
                    "username": username,
                    "token": password_or_token,
                    "created_at": datetime.now().isoformat(),
                },
            )

        new_src = {
            "id": source_id,
            "provider": provider.lower().strip() or "ical",
            "name": name.strip() or "Externe Quelle",
            "url": url.strip(),
            "color": color or "primary",
            "hasAuth": bool(username or password_or_token),
            "enabled": True,
            "lastSync": None,
            "lastStatus": "Verbunden — Synchronisation läuft...",
        }
        cal_data["settings"].setdefault("syncSources", []).append(new_src)
        cls.save_calendar_data(cal_data)

        # Trigger sync via sync_calendar.py if URL is provided
        sync_script = os.path.join(BALONIX_DIR, "scripts", "calendar", "sync_calendar.py")
        if os.path.exists(sync_script) and url.strip():
            try:
                import importlib.util
                spec = importlib.util.spec_from_file_location("sync_calendar", sync_script)
                if spec and spec.loader:
                    mod = importlib.util.module_from_spec(spec)
                    spec.loader.exec_module(mod)
                    mod.sync_all()
            except Exception as e:
                print(f"[CalendarNotesDomain] Sync warning: {e}", file=sys.stderr)

        # Also sync notes vault
        cls.sync_notes_vault()
        return new_src

    @classmethod
    def remove_sync_source(cls, source_id: str) -> Dict[str, Any]:
        sync_script = os.path.join(BALONIX_DIR, "scripts", "calendar", "sync_calendar.py")
        if os.path.exists(sync_script):
            try:
                import importlib.util
                spec = importlib.util.spec_from_file_location("sync_calendar", sync_script)
                if spec and spec.loader:
                    mod = importlib.util.module_from_spec(spec)
                    spec.loader.exec_module(mod)
                    return mod.remove_source(source_id)
            except Exception:
                pass
        cal_data = cls.load_calendar_data()
        sources = cal_data["settings"].get("syncSources", [])
        cal_data["settings"]["syncSources"] = [
            s for s in sources if s.get("id") != source_id and s.get("name") != source_id
        ]
        cls.save_calendar_data(cal_data)
        return {"status": "success"}

    # ── NOTES VAULT & BIDIRECTIONAL MARKDOWN SYNC ──────────────────────────

    @classmethod
    def ensure_notes_vault(cls) -> None:
        try:
            os.makedirs(CONFIG_DIR, exist_ok=True)
            os.makedirs(NOTES_VAULT_DIR, exist_ok=True)
            os.makedirs(ESSENTIAL_SYNC_DIR, exist_ok=True)
            if not os.path.exists(NOTES_INDEX_FILE):
                welcome_note = {
                    "id": "note_welcome",
                    "title": "Willkommen in Balonix Space Notizen",
                    "content": (
                        "Deine Notizen werden automatisch als saubere Markdown-Dateien in `~/Notizen/` "
                        "gespeichert und sind sofort über die AGS/Astal-Leiste sowie über **Balo** (`Mod+Space`) abrufbar.\n\n"
                        "- Nutze `#tags` wie #studio, #kunde oder #idee zur Gruppierung\n"
                        "- Pinne wichtige Notizen für die Top-Bar an\n"
                        "- Synchronisiere externe Notizen & Nothing Essential Space über die Einstellungen"
                    ),
                    "tags": ["studio", "balonix"],
                    "color": "primary",
                    "pinned": True,
                    "source": "local",
                    "linkedEventId": "",
                    "createdAt": datetime.now().strftime("%Y-%m-%d %H:%M"),
                    "updatedAt": datetime.now().strftime("%Y-%m-%d %H:%M"),
                    "filePath": os.path.join(NOTES_VAULT_DIR, "willkommen-in-balonix-space-notizen.md"),
                }
                cls._write_note_markdown(welcome_note)
                cls.save_notes_data({"notes": [welcome_note], "lastVaultSync": datetime.now().strftime("%Y-%m-%d %H:%M:%S")})
        except OSError:
            pass

    @classmethod
    def load_notes_data(cls) -> Dict[str, Any]:
        cls.ensure_notes_vault()
        try:
            with open(NOTES_INDEX_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
            if isinstance(data, dict) and isinstance(data.get("notes"), list):
                return data
        except Exception:
            pass
        return {"notes": [], "lastVaultSync": None}

    @classmethod
    def save_notes_data(cls, data: Dict[str, Any]) -> None:
        os.makedirs(CONFIG_DIR, exist_ok=True)
        with open(NOTES_INDEX_FILE, "w", encoding="utf-8") as f:
            json.dump(data, f, indent=2, ensure_ascii=False)

    @staticmethod
    def _extract_tags(text: str) -> List[str]:
        found = re.findall(r"(?:^|\s)#([a-zA-Z0-9äöüÄÖÜß_\-]+)", text)
        seen = []
        for t in found:
            tl = t.lower()
            if tl not in seen:
                seen.append(tl)
        return seen

    @classmethod
    def _write_note_markdown(cls, note: Dict[str, Any]) -> str:
        os.makedirs(NOTES_VAULT_DIR, exist_ok=True)
        fpath = note.get("filePath")
        if not fpath:
            slug = _slugify(note.get("title") or note.get("id", "notiz"))
            fpath = os.path.join(NOTES_VAULT_DIR, f"{slug}.md")
            note["filePath"] = fpath

        tags_str = ", ".join(note.get("tags", []))
        frontmatter = [
            "---",
            f"id: {note.get('id', '')}",
            f"title: \"{str(note.get('title', '')).replace('\"', '\\\"')}\"",
            f"pinned: {'true' if note.get('pinned') else 'false'}",
            f"color: {note.get('color', 'primary')}",
            f"source: {note.get('source', 'local')}",
            f"tags: [{tags_str}]",
            f"updatedAt: \"{note.get('updatedAt', '')}\"",
            "---",
            "",
            note.get("content", ""),
            "",
        ]
        try:
            with open(fpath, "w", encoding="utf-8") as f:
                f.write("\n".join(frontmatter))
        except Exception as e:
            print(f"[CalendarNotesDomain] Markdown write warning: {e}", file=sys.stderr)
        return fpath

    @classmethod
    def _parse_markdown_file(cls, md_path: Path, default_source: str = "local") -> Optional[Dict[str, Any]]:
        try:
            raw = md_path.read_text(encoding="utf-8", errors="ignore")
        except Exception:
            return None

        meta: Dict[str, str] = {}
        body = raw
        if raw.startswith("---\n"):
            parts = raw.split("\n---\n", 1)
            if len(parts) == 2:
                fm_lines = parts[0].splitlines()[1:]
                body = parts[1].strip()
                for line in fm_lines:
                    if ":" in line:
                        k, v = line.split(":", 1)
                        meta[k.strip()] = v.strip().strip('"').strip("'")

        title = meta.get("title")
        if not title:
            # Check first markdown heading or filename
            first_line = body.splitlines()[0].strip() if body.strip() else ""
            if first_line.startswith("#"):
                title = first_line.lstrip("#").strip()
                body = "\n".join(body.splitlines()[1:]).strip()
            else:
                title = md_path.stem.replace("-", " ").replace("_", " ").title()

        tags_raw = meta.get("tags", "").strip("[]")
        tags = [t.strip() for t in tags_raw.split(",") if t.strip()] if tags_raw else []
        for auto_tag in cls._extract_tags(body):
            if auto_tag not in tags:
                tags.append(auto_tag)

        mtime_str = datetime.fromtimestamp(md_path.stat().st_mtime).strftime("%Y-%m-%d %H:%M")
        note_id = meta.get("id") or f"md_{abs(hash(str(md_path)))}"

        return {
            "id": note_id,
            "title": title,
            "content": body,
            "tags": tags,
            "color": meta.get("color", "primary"),
            "pinned": meta.get("pinned", "false").lower() == "true",
            "source": meta.get("source", default_source),
            "linkedEventId": meta.get("linkedEventId", ""),
            "createdAt": meta.get("createdAt", mtime_str),
            "updatedAt": meta.get("updatedAt", mtime_str),
            "filePath": str(md_path),
        }

    @classmethod
    def sync_notes_vault(cls) -> Dict[str, Any]:
        """
        Synchronizes ~/Notizen/*.md and ~/Notizen/Nothing-Essential/*.md with ~/.config/balonix/notes.json.
        """
        data = cls.load_notes_data()
        existing_by_path = {n.get("filePath"): n for n in data.get("notes", []) if n.get("filePath")}
        existing_by_id = {n.get("id"): n for n in data.get("notes", []) if n.get("id")}

        discovered_notes: List[Dict[str, Any]] = []
        seen_ids = set()

        for folder, source_label in [(Path(NOTES_VAULT_DIR), "local"), (Path(ESSENTIAL_SYNC_DIR), "nothing-essential")]:
            if not folder.exists():
                continue
            for md_file in sorted(folder.glob("*.md")):
                parsed = cls._parse_markdown_file(md_file, default_source=source_label)
                if not parsed:
                    continue
                nid = parsed["id"]
                if nid in seen_ids:
                    continue
                seen_ids.add(nid)
                discovered_notes.append(parsed)

        # Preserve any notes in JSON that didn't have a markdown file yet, and write their markdown file
        for note in data.get("notes", []):
            nid = note.get("id")
            fpath = note.get("filePath")
            if nid not in seen_ids:
                if not fpath or not os.path.exists(fpath):
                    cls._write_note_markdown(note)
                discovered_notes.append(note)
                seen_ids.add(nid)

        # Sort: pinned first, then updatedAt descending
        discovered_notes.sort(
            key=lambda n: (1 if n.get("pinned") else 0, n.get("updatedAt", "")),
            reverse=True,
        )

        data["notes"] = discovered_notes
        data["lastVaultSync"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        cls.save_notes_data(data)
        return {
            "status": "success",
            "count": len(discovered_notes),
            "lastVaultSync": data["lastVaultSync"],
        }

    @classmethod
    def add_note(
        cls,
        title: str,
        content: str = "",
        color: str = "primary",
        pinned: bool = False,
        tags: Optional[List[str]] = None,
        source: str = "local",
        linked_event_id: str = "",
    ) -> Dict[str, Any]:
        """Creates a new note in both ~/.config/balonix/notes.json and ~/Notizen/."""
        data = cls.load_notes_data()
        clean_title = title.strip()
        clean_content = content.strip()
        if not clean_title and clean_content:
            first_line = clean_content.splitlines()[0].lstrip("#").strip()
            clean_title = first_line[:60]
        if not clean_title:
            clean_title = f"Notiz vom {datetime.now().strftime('%d.%m. %H:%M')}"

        merged_tags = list(tags or [])
        for t in cls._extract_tags(f"{clean_title} {clean_content}"):
            if t not in merged_tags:
                merged_tags.append(t)

        now_str = datetime.now().strftime("%Y-%m-%d %H:%M")
        note_id = f"note_{int(time.time() * 1000)}"
        target_dir = ESSENTIAL_SYNC_DIR if source == "nothing-essential" else NOTES_VAULT_DIR
        slug = _slugify(clean_title)
        fpath = os.path.join(target_dir, f"{slug}-{int(time.time()) % 10000}.md")

        new_note = {
            "id": note_id,
            "title": clean_title,
            "content": clean_content,
            "tags": merged_tags,
            "color": color or "primary",
            "pinned": bool(pinned),
            "source": source,
            "linkedEventId": linked_event_id,
            "createdAt": now_str,
            "updatedAt": now_str,
            "filePath": fpath,
        }
        cls._write_note_markdown(new_note)
        notes = data.get("notes", [])
        notes.insert(0, new_note)
        notes.sort(key=lambda n: (1 if n.get("pinned") else 0, n.get("updatedAt", "")), reverse=True)
        data["notes"] = notes
        data["lastVaultSync"] = datetime.now().strftime("%Y-%m-%d %H:%M:%S")
        cls.save_notes_data(data)
        return new_note

    @classmethod
    def update_note(cls, note_id: str, updates: Dict[str, Any]) -> Optional[Dict[str, Any]]:
        data = cls.load_notes_data()
        updated_obj = None
        for note in data.get("notes", []):
            if str(note.get("id")) == str(note_id):
                for k in ("title", "content", "color", "pinned", "tags", "linkedEventId"):
                    if k in updates and updates[k] is not None:
                        note[k] = updates[k]
                # Refresh tags from content
                auto_tags = cls._extract_tags(f"{note.get('title', '')} {note.get('content', '')}")
                cur_tags = note.get("tags", [])
                for t in auto_tags:
                    if t not in cur_tags:
                        cur_tags.append(t)
                note["tags"] = cur_tags
                note["updatedAt"] = datetime.now().strftime("%Y-%m-%d %H:%M")
                cls._write_note_markdown(note)
                updated_obj = note
                break

        if updated_obj:
            data["notes"].sort(
                key=lambda n: (1 if n.get("pinned") else 0, n.get("updatedAt", "")),
                reverse=True,
            )
            cls.save_notes_data(data)
        return updated_obj

    @classmethod
    def delete_note(cls, note_id: str) -> bool:
        data = cls.load_notes_data()
        remaining = []
        removed_path = None
        for note in data.get("notes", []):
            if str(note.get("id")) == str(note_id):
                removed_path = note.get("filePath")
            else:
                remaining.append(note)
        if len(remaining) != len(data.get("notes", [])):
            if removed_path and os.path.exists(removed_path):
                try:
                    os.remove(removed_path)
                except Exception:
                    pass
            data["notes"] = remaining
            cls.save_notes_data(data)
            return True
        return False

    @classmethod
    def search_calendar_and_notes(cls, query: str) -> Dict[str, Any]:
        """Fast semantic/keyword search across all calendar events and notes for Balo."""
        q_lower = query.strip().lower()
        tokens = [t for t in re.split(r"\s+", q_lower) if len(t) >= 2 and t not in {
            "was", "wann", "wie", "wo", "steht", "mein", "meine", "meinem", "im", "in",
            "kalender", "notiz", "notizen", "termin", "termine", "heute", "morgen", "woche"
        }]

        cal_data = cls.load_calendar_data()
        notes_data = cls.load_notes_data()

        matched_events = []
        for ev in cal_data.get("events", []):
            hay = f"{ev.get('title', '')} {ev.get('description', '')} {ev.get('date', '')} {ev.get('category', '')}".lower()
            if not tokens or any(tok in hay for tok in tokens):
                matched_events.append(ev)
        matched_events.sort(key=lambda x: (x.get("date", ""), x.get("startTime", "00:00")))

        matched_notes = []
        for note in notes_data.get("notes", []):
            hay = f"{note.get('title', '')} {note.get('content', '')} {' '.join(note.get('tags', []))}".lower()
            if not tokens or any(tok in hay for tok in tokens):
                matched_notes.append(note)

        return {
            "upcoming_events": cls.get_upcoming_events(days=14),
            "matched_events": matched_events[:15],
            "matched_notes": matched_notes[:15],
            "total_events": len(cal_data.get("events", [])),
            "total_notes": len(notes_data.get("notes", [])),
            "vault_dir": NOTES_VAULT_DIR,
        }

    @classmethod
    def get_summary_for_balo(cls, query: str = "") -> str:
        """Returns a formatted German context block of Calendar & Notes for Balo's search/chat talent."""
        res = cls.search_calendar_and_notes(query)
        today_str = datetime.now().strftime("%Y-%m-%d (%A)")
        lines = [f"[KALENDER & NOTIZEN STATUS — Heute ist {today_str}]:"]

        upcoming = res["upcoming_events"]
        if upcoming:
            lines.append("Kommende Termine (nächste 14 Tage):")
            for ev in upcoming[:10]:
                src = f" [{ev.get('source')}]" if ev.get("isSynced") and ev.get("source") else ""
                lines.append(
                    f"  • {ev.get('date')} | {ev.get('startTime', '')}–{ev.get('endTime', '')}: "
                    f"{ev.get('title', 'Termin')}{src}"
                )
        else:
            lines.append("Kommende Termine: Keine eingetragenen Termine in den nächsten 14 Tagen.")

        notes = res["matched_notes"] or cls.load_notes_data().get("notes", [])[:8]
        if notes:
            lines.append(f"Aktuelle Notizen (aus {NOTES_VAULT_DIR}):")
            for n in notes[:8]:
                pin = "📌 " if n.get("pinned") else ""
                tags = f" (#{', #'.join(n.get('tags', []))})" if n.get("tags") else ""
                snippet = (n.get("content", "") or "").replace("\n", " ")[:120]
                lines.append(f"  • {pin}{n.get('title')}{tags}: {snippet}")
        else:
            lines.append("Aktuelle Notizen: Noch keine Notizen vorhanden.")

        return "\n".join(lines)


def main():
    if len(sys.argv) < 2:
        print(json.dumps({
            "calendar": CalendarNotesDomain.load_calendar_data(),
            "notes": CalendarNotesDomain.load_notes_data(),
        }))
        return

    cmd = sys.argv[1]
    args = sys.argv[2:]

    if cmd == "sync-notes":
        print(json.dumps(CalendarNotesDomain.sync_notes_vault()))
    elif cmd == "add-note":
        title = args[0] if len(args) > 0 else ""
        content = args[1] if len(args) > 1 else ""
        color = args[2] if len(args) > 2 else "primary"
        pinned = (args[3].lower() in ("true", "1", "yes")) if len(args) > 3 else False
        source = args[4] if len(args) > 4 else "local"
        print(json.dumps(CalendarNotesDomain.add_note(title, content, color=color, pinned=pinned, source=source)))
    elif cmd == "update-note":
        if len(args) >= 2:
            nid = args[0]
            updates = json.loads(args[1])
            print(json.dumps(CalendarNotesDomain.update_note(nid, updates) or {}))
    elif cmd == "delete-note":
        if args:
            print(json.dumps({"deleted": CalendarNotesDomain.delete_note(args[0])}))
    elif cmd == "toggle-pin-note":
        if args:
            nid = args[0]
            data = CalendarNotesDomain.load_notes_data()
            for n in data.get("notes", []):
                if str(n.get("id")) == str(nid):
                    print(json.dumps(CalendarNotesDomain.update_note(nid, {"pinned": not n.get("pinned", False)}) or {}))
                    break
    elif cmd == "add-event":
        if len(args) >= 2:
            title = args[0]
            date_str = args[1]
            start_t = args[2] if len(args) > 2 else "12:00"
            end_t = args[3] if len(args) > 3 else "13:00"
            color = args[4] if len(args) > 4 else "primary"
            desc = args[5] if len(args) > 5 else ""
            print(json.dumps(CalendarNotesDomain.add_event(title, date_str, start_t, end_t, color, desc)))
    elif cmd == "delete-event":
        if args:
            print(json.dumps({"deleted": CalendarNotesDomain.delete_event(args[0])}))
    elif cmd == "connect-source":
        if len(args) >= 3:
            prov, name, url = args[0], args[1], args[2]
            color = args[3] if len(args) > 3 else "primary"
            user = args[4] if len(args) > 4 else ""
            token = args[5] if len(args) > 5 else ""
            print(json.dumps(CalendarNotesDomain.connect_sync_source(prov, name, url, color, user, token)))
    elif cmd == "summary":
        q = args[0] if args else ""
        print(CalendarNotesDomain.get_summary_for_balo(q))
    else:
        print(json.dumps({"error": f"Unknown command: {cmd}"}))


if __name__ == "__main__":
    try:
        main()
    except OSError as exc:
        print(json.dumps({"error": str(exc)}), file=sys.stderr)
        sys.exit(1)
