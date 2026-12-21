"""
Balonix System & Desktop MCP Connector
Exposes lean system management tools via the standard MCP protocol.
"""

import subprocess
from typing import Dict, Any, List

from balo_engine.context import ContextEngine
from balo_engine.domains.audio import AudioDomain
from balo_engine.domains.display import DisplayDomain
from balo_engine.domains.theme import ThemeDomain
from balo_engine.domains.system_info import SystemInfoDomain
from balo_engine.domains.vision import VisionDomain
from balo_engine.domains.voice import VoiceDomain


class SystemConnector:
    """Provides lean, validated desktop and system management tools."""

    @classmethod
    def get_tools_manifest(cls) -> List[Dict[str, Any]]:
        return [
            {
                "name": "desktop_inspect_state",
                "description": "Liefert den aktuellen Desktop-Zustand (aktives Fenster, Audio-Lautstärke, Akku, Thema).",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_set_audio_volume",
                "description": "Ändert die Gesamtlautstärke in Prozent (z. B. 45 oder +5% / -5%).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "volume": {"type": "string", "description": "Zielwert wie '50%' oder '+10%'"}
                    },
                    "required": ["volume"],
                },
            },
            {
                "name": "desktop_toggle_spatial_audio",
                "description": "Schaltet den 7.1 HRTF Binaural Surround Sound Umschalter um.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_get_display_status",
                "description": "Liefert alle angeschlossenen Monitore, Auflösungen, Skalierungen, Caffeine- und Performance-Modus.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_adjust_display_scale",
                "description": "Passt die Skalierung des Monitors an (+, -, 1.25, 125%).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "value": {"type": "string", "description": "Skalierungswert wie '+', '-', '1.25'"},
                        "port": {"type": "string", "description": "Optionaler Monitor-Port (z. B. DP-1)"}
                    },
                    "required": ["value"]
                },
            },
            {
                "name": "desktop_rotate_monitor",
                "description": "Dreht den aktiven oder angegebenen Monitor (cw, ccw, 180, normal).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "mode": {"type": "string", "description": "Drehung: cw, ccw, 180, normal"},
                        "port": {"type": "string", "description": "Optionaler Monitor-Port"}
                    }
                },
            },
            {
                "name": "desktop_toggle_caffeine",
                "description": "Schaltet den Caffeine / Ruhezustand-Verhinderer (systemd-inhibit) um.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_get_theme_status",
                "description": "Liefert den Theme-Zustand (Dark/Light, Matugen Palette, Wallpaper, Schriftart, Cursor).",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_toggle_theme_mode",
                "description": "Schaltet zwischen Dunkelmodus und Hellmodus um.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_set_theme_scheme",
                "description": "Setzt das Matugen Farbschema (z. B. scheme-vibrant, scheme-tonal-spot, scheme-expressive).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "scheme": {"type": "string", "description": "Farbschema-Name"}
                    },
                    "required": ["scheme"]
                },
            },
            {
                "name": "desktop_cycle_wallpaper",
                "description": "Wechselt zum nächsten Wallpaper und generiert Farben neu.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_set_system_font",
                "description": "Setzt die globale System-Schriftart und interpoliert UI-Templates.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "font": {"type": "string", "description": "Schriftfamilie wie Geist, Inter, Iosevka Nerd Font"},
                        "size": {"type": "integer", "description": "Optionale Schriftgröße in pt"}
                    },
                    "required": ["font"]
                },
            },
            {
                "name": "desktop_get_hardware_status",
                "description": "Liefert GPU (Temp, VRAM, Power), CPU-Last, RAM-Verbrauch und Uptime.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_get_nixos_status",
                "description": "Liefert die aktuelle NixOS-Generation und Rollback-Historie.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_get_media_status",
                "description": "Liefert den aktuellen Medienplayer-Status (Interpret, Titel, Play/Pause).",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "desktop_control_media",
                "description": "Steuert die Medienwiedergabe (play-pause, next, previous, stop).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": {
                            "type": "string",
                            "enum": ["play-pause", "play", "pause", "next", "previous", "stop"],
                            "description": "Mediensteuerungs-Befehl"
                        }
                    },
                    "required": ["action"]
                },
            },
            {
                "name": "desktop_capture_window",
                "description": "Erfasst einen datenschutzgeprüften Screenshot des aktiven Fensters (SecretShield).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "max_dim": {"type": "integer", "description": "Maximale Kantenlänge in Pixeln (Standard 1024)"},
                        "quality": {"type": "integer", "description": "JPEG-Qualität (1-100, Standard 80)"}
                    }
                },
            },
            {
                "name": "desktop_capture_screen",
                "description": "Erfasst einen Screenshot des aktiven Monitors oder gesamten Desktops.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "output": {"type": "string", "description": "Monitorname wie HDMI-A-1, DP-1, oder null für aktiven Monitor"},
                        "max_dim": {"type": "integer", "description": "Maximale Kantenlänge in Pixeln (Standard 1280)"},
                        "quality": {"type": "integer", "description": "JPEG-Qualität (1-100, Standard 80)"}
                    }
                },
            },
            {
                "name": "desktop_speak_text",
                "description": "Liest Text laut vor (TTS via PipeWire/spd-say/piper, SecretShield-geprüft).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string", "description": "Der vorzulesende Text"},
                        "engine": {"type": "string", "enum": ["auto", "spd-say", "piper"], "description": "Optionale TTS-Engine"},
                        "speed": {"type": "number", "description": "Sprechgeschwindigkeit (z. B. 1.0, 1.2)"}
                    },
                    "required": ["text"]
                },
            },
            {
                "name": "desktop_record_audio",
                "description": "Nimmt Mikrofon-Audio über das native PipeWire-Subsystem auf.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "duration": {"type": "number", "description": "Aufnahmedauer in Sekunden (Standard 3.0)"}
                    }
                },
            },
        ]

    @classmethod
    def call_tool(cls, name: str, arguments: Dict[str, Any]) -> Dict[str, Any]:
        if name == "desktop_inspect_state":
            return ContextEngine.get_full_context()
        elif name == "desktop_set_audio_volume":
            return AudioDomain.set_volume(arguments.get("volume", "50%"))
        elif name == "desktop_toggle_spatial_audio":
            return AudioDomain.toggle_surround()
        elif name == "desktop_get_display_status":
            return DisplayDomain.get_status()
        elif name == "desktop_adjust_display_scale":
            return DisplayDomain.adjust_scale(
                port=arguments.get("port"),
                val_or_delta=arguments.get("value", "+"),
            )
        elif name == "desktop_rotate_monitor":
            return DisplayDomain.rotate_monitor(
                port=arguments.get("port"),
                mode=arguments.get("mode", "cw"),
            )
        elif name == "desktop_toggle_caffeine":
            return DisplayDomain.toggle_idle_inhibit()
        elif name == "desktop_get_theme_status":
            return ThemeDomain.get_status()
        elif name == "desktop_toggle_theme_mode":
            return ThemeDomain.toggle_mode()
        elif name == "desktop_set_theme_scheme":
            return ThemeDomain.set_scheme(arguments.get("scheme", "scheme-tonal-spot"))
        elif name == "desktop_cycle_wallpaper":
            return ThemeDomain.cycle_wallpaper()
        elif name == "desktop_set_system_font":
            return ThemeDomain.set_font(
                font_family=arguments.get("font", "Geist"),
                font_size=arguments.get("size"),
            )
        elif name == "desktop_get_hardware_status":
            return SystemInfoDomain.get_hardware_status()
        elif name == "desktop_get_system_identity":
            return SystemInfoDomain.get_system_identity()
        elif name == "desktop_get_deep_niri_report":
            return DisplayDomain.get_deep_niri_report()
        elif name == "desktop_set_monitor_mode":
            return DisplayDomain.set_monitor_mode(
                port=arguments.get("port"),
                mode=arguments.get("mode", "max_hz"),
            )
        elif name == "desktop_set_monitor_vrr":
            return DisplayDomain.set_monitor_vrr(
                port=arguments.get("port"),
                enable=bool(arguments.get("enable", True)),
            )
        elif name == "desktop_get_nixos_status":
            return SystemInfoDomain.get_nixos_status()
        elif name == "desktop_get_media_status":
            return SystemInfoDomain.get_media_status()
        elif name == "desktop_control_media":
            return SystemInfoDomain.control_media(arguments.get("action", "play-pause"))
        elif name == "desktop_capture_window":
            return VisionDomain.capture_window(
                max_dim=arguments.get("max_dim", 1024),
                quality=arguments.get("quality", 80),
            )
        elif name == "desktop_capture_screen":
            return VisionDomain.capture_screen(
                output_name=arguments.get("output"),
                max_dim=arguments.get("max_dim", 1280),
                quality=arguments.get("quality", 80),
            )
        elif name == "desktop_speak_text":
            return VoiceDomain.speak(
                text=arguments.get("text", ""),
                engine=arguments.get("engine", "auto"),
                speed=float(arguments.get("speed", 1.0)),
            )
        elif name == "desktop_record_audio":
            return VoiceDomain.record(
                duration_s=float(arguments.get("duration", 3.0)),
            )
        return {"error": f"Unbekanntes System-Werkzeug: '{name}'"}
