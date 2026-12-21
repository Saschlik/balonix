"""
BalonixOS Calendar, Notes & Essential Space MCP Connector
Exposes Calendar events, Markdown Notes Vault, and Sync tools via the MCP Hub.
"""

from typing import Dict, Any, List
from balo_engine.domains.calendar_notes import CalendarNotesDomain


class CalendarNotesConnector:
    """Provides native Calendar & Notes tools for Balo and MCP clients."""

    @classmethod
    def get_tools_manifest(cls) -> List[Dict[str, Any]]:
        return [
            {
                "name": "calendar_get_upcoming",
                "description": "Liefert kommende Kalender-Termine der nächsten N Tage (inkl. Google/CalDAV/iCal-Synchronisation).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "days": {"type": "integer", "description": "Zeitraum in Tagen (Standard: 14)"}
                    },
                },
            },
            {
                "name": "calendar_add_event",
                "description": "Trägt einen neuen Termin in den Balonix-Kalender ein.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string", "description": "Titel des Termins"},
                        "date": {"type": "string", "description": "Datum im Format YYYY-MM-DD"},
                        "startTime": {"type": "string", "description": "Startzeit HH:MM (z. B. 14:00)"},
                        "endTime": {"type": "string", "description": "Endzeit HH:MM (z. B. 15:00)"},
                        "color": {"type": "string", "description": "Farbe: primary, red, green"},
                        "description": {"type": "string", "description": "Optionale Notiz zum Termin"},
                    },
                    "required": ["title", "date"],
                },
            },
            {
                "name": "notes_search",
                "description": "Durchsucht alle lokalen Markdown-Notizen (~/Notizen) und Nothing Essential Space Notizen.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string", "description": "Suchbegriff oder Tag"}
                    },
                },
            },
            {
                "name": "notes_create",
                "description": "Erstellt eine neue Markdown-Notiz in ~/Notizen und im AGS/Astal-Notizen-Tab.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string", "description": "Titel der Notiz"},
                        "content": {"type": "string", "description": "Inhalt der Notiz (Markdown + #tags)"},
                        "pinned": {"type": "boolean", "description": "Oben im AGS/Astal-Notizen-Tab anheften"},
                        "source": {"type": "string", "description": "local oder nothing-essential"},
                    },
                    "required": ["title"],
                },
            },
        ]

    @classmethod
    def call_tool(cls, name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
        if name == "calendar_get_upcoming":
            days = int(arguments.get("days", 14) or 14)
            return {
                "status": "ok",
                "events": CalendarNotesDomain.get_upcoming_events(days=days),
            }
        elif name == "calendar_add_event":
            ev = CalendarNotesDomain.add_event(
                title=str(arguments.get("title", "Neuer Termin")),
                date_str=str(arguments.get("date", "")),
                start_time=str(arguments.get("startTime", "12:00")),
                end_time=str(arguments.get("endTime", "13:00")),
                color=str(arguments.get("color", "primary")),
                description=str(arguments.get("description", "")),
            )
            return {"status": "ok", "event": ev}
        elif name == "notes_search":
            q = str(arguments.get("query", ""))
            return CalendarNotesDomain.search_calendar_and_notes(q)
        elif name == "notes_create":
            note = CalendarNotesDomain.add_note(
                title=str(arguments.get("title", "")),
                content=str(arguments.get("content", "")),
                pinned=bool(arguments.get("pinned", False)),
                source=str(arguments.get("source", "local")),
            )
            return {"status": "ok", "note": note}
        return {"error": f"Unbekanntes Calendar/Notes-Werkzeug: {name}"}
