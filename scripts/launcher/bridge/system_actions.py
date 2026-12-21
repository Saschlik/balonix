"""System quick actions and user file search for Balonix Launcher."""

from __future__ import annotations

import os
import re
import shlex
import shutil
import subprocess


def _default_repo_dir() -> str:
    return os.environ.get("BALONIX_REPO") or os.path.expanduser("~/balonixOS")


def get_system_actions(query, repo_dir=None):
    q = query.strip().lower()
    if not q:
        return []

    repo = repo_dir or _default_repo_dir()
    actions_def = [
        {
            "match": ["settings", "einstellungen", "konfiguration", "system", "balo", "ser"],
            "name": "⚙ BalonixOS Einstellungen",
            "description": "Systemeinstellungen, Audio, Monitore & Theme",
            "exec": "cmd:uwsm app -- balonix-settings",
            "icon": "⚙",
            "category": "Einstellungen",
        },
        {
            "match": ["audio", "sound", "mixer", "lautstärke", "volume", "mic", "mikrofon"],
            "name": "🔊 Audio Mixer (pwvucontrol)",
            "description": "Lautstärke pro Anwendung und Ein-/Ausgänge regeln",
            "exec": "cmd:pwvucontrol",
            "icon": "🔊",
            "category": "Audio",
        },
        {
            "match": ["song", "musik", "shazam", "songrec", "track", "erkennen", "lied", "music"],
            "name": "🎵 Musik erkennen (SongRec)",
            "description": "Erkennt aktuell laufende oder über Mikrofon gehörte Musik",
            "exec": f"cmd:{os.path.join(repo, 'scripts/music/music_recognition.sh')}",
            "icon": "🎵",
            "category": "Audio",
        },
        {
            "match": ["patchbay", "qpwgraph", "pipewire", "routing", "graph"],
            "name": "🎚 PipeWire Routing Graph (qpwgraph)",
            "description": "Audiokanäle und Streams visuell patchen",
            "exec": "cmd:qpwgraph",
            "icon": "🎚",
            "category": "Audio",
        },
        {
            "match": ["monitor", "display", "canvas", "screen", "bildschirm", "auflösung"],
            "name": "🖥 Niri Monitor Layout (Niri Canvas)",
            "description": "Monitore anordnen, skalieren und drehen",
            "exec": "cmd:niri-canvas",
            "icon": "🖥",
            "category": "Display",
        },
        {
            "match": ["theme", "wallpaper", "dark", "light", "dunkel", "hell"],
            "name": "🎨 Theme Umschalten (Dark / Light)",
            "description": "Material 3 Theming zwischen Hell- und Dunkelmodus wechseln",
            "exec": f"cmd:{os.path.join(repo, 'scripts/theme_matugen/theme_ctl.sh')} toggle",
            "icon": "🎨",
            "category": "Design",
        },
        {
            "match": ["wallpaper", "hintergrund", "random", "zufall"],
            "name": "🌈 Neues Zufälliges Wallpaper & Theme",
            "description": "Neues Hintergrundbild wählen und Farbpalette neu generieren",
            "exec": f"cmd:{os.path.join(repo, 'scripts/theme_matugen/theme_ctl.sh')} random",
            "icon": "🌈",
            "category": "Design",
        },
        {
            "match": ["bluetooth", "blueman", "bt", "geräte"],
            "name": "🔵 Bluetooth Manager (Blueman)",
            "description": "Bluetooth-Geräte koppeln und verwalten",
            "exec": "cmd:blueman-manager",
            "icon": "🔵",
            "category": "Hardware",
        },
        {
            "match": ["fastfetch", "specs", "hardware", "systeminfo", "neofetch", "info"],
            "name": "💻 System Information (Fastfetch)",
            "description": "Hardware- und Systemdetails im Terminal anzeigen",
            "exec": "cmd:ghostty -e fastfetch",
            "icon": "💻",
            "category": "System",
        },
        {
            "match": ["reboot", "neustart", "restart"],
            "name": "🔄 System Neustarten (Reboot)",
            "description": "System sofort ordnungsgemäß neu starten",
            "exec": "cmd:systemctl reboot",
            "icon": "🔄",
            "category": "Power",
        },
        {
            "match": ["shutdown", "poweroff", "herunterfahren", "ausschalten", "aus"],
            "name": "⏻ System Herunterfahren (Poweroff)",
            "description": "Computer vollständig ausschalten",
            "exec": "cmd:systemctl poweroff",
            "icon": "⏻",
            "category": "Power",
        },
        {
            "match": ["logout", "abmelden", "session", "exit"],
            "name": "🚪 Abmelden (Session beenden)",
            "description": "Niri Wayland-Sitzung beenden",
            "exec": "cmd:niri msg action quit",
            "icon": "🚪",
            "category": "Sitzung",
        },
        {
            "match": ["monitore aus", "displays aus", "screen off", "power-off-monitors"],
            "name": "🌙 Monitore ausschalten (Standby)",
            "description": "Displays sofort in den Ruhezustand versetzen",
            "exec": "cmd:niri msg action power-off-monitors",
            "icon": "🌙",
            "category": "Display",
        },
    ]

    actions = []
    for item in actions_def:
        if any(m.startswith(q) or q in m for m in item["match"]):
            actions.append({
                "id": -1,
                "name": item["name"],
                "description": item["description"],
                "exec": item["exec"],
                "icon": item["icon"],
                "category": item.get("category", "Aktion"),
            })

    if q.startswith("kill "):
        target_proc = q[5:].strip()
        if target_proc:
            actions.append({
                "id": -1,
                "name": f"💀 Beende Prozess '{target_proc}'",
                "description": f"Führe 'pkill -f {target_proc}' aus",
                "exec": f"cmd:pkill -f {shlex.quote(target_proc)}",
                "icon": "💀",
                "category": "Prozess",
            })
    return actions


def get_file_search_results(query, max_results=6):
    q = query.strip()
    if not q:
        return []

    is_explicit = q.startswith(("/", "~", "file:", "find:"))
    if is_explicit:
        clean_q = re.sub(r"^(file:|find:)\s*", "", q)
        search_path = os.path.expanduser(clean_q)
    else:
        search_path = q

    if not is_explicit and len(q) < 2:
        return []

    results = []
    try:
        home = os.path.expanduser("~")
        if shutil.which("fd"):
            cmd = [
                "fd", "--max-results", str(max_results),
                "--exclude", ".git",
                "--exclude", ".cache",
                "--exclude", "node_modules",
                "--exclude", ".cargo",
                "--exclude", "target",
                "--exclude", ".gemini",
                "--exclude", ".antigravity-ide",
                "--exclude", ".local/share/Trash",
                "--exclude", ".var",
                "--exclude", "Games",
                "--exclude", ".steam",
                "--exclude", "level0-secrets",
                "--exclude", ".ssh",
                "--exclude", ".gnupg",
                "--exclude", ".aws",
                "--exclude", ".kube",
                "--exclude", ".password-store",
                "--exclude", "*.age",
                search_path, home,
            ]
            proc = subprocess.run(
                cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, timeout=0.8
            )
            lines = proc.stdout.strip().split("\n")
            for line in lines:
                if not line:
                    continue
                if any(
                    s in line
                    for s in ["level0-secrets", "/.ssh/", "/.gnupg/", "/.aws/", "/.kube/", ".age"]
                ):
                    continue
                basename = os.path.basename(line.rstrip("/"))
                is_dir = os.path.isdir(line)
                ext = os.path.splitext(basename)[1].lower() if not is_dir else ""

                if is_dir:
                    icon, cat = "📁", "Ordner"
                elif ext in [".pdf", ".txt", ".md", ".doc", ".docx", ".odt", ".rtf"]:
                    icon, cat = "📄", "Dokument"
                elif ext in [".png", ".jpg", ".jpeg", ".webp", ".svg", ".gif", ".avif", ".bmp"]:
                    icon, cat = "🖼", "Bild"
                elif ext in [".mp3", ".wav", ".flac", ".ogg", ".m4a", ".aac"]:
                    icon, cat = "🎵", "Audio"
                elif ext in [".mp4", ".mkv", ".webm", ".mov", ".avi"]:
                    icon, cat = "🎬", "Video"
                elif ext in [".nix", ".kdl", ".py", ".rs", ".js", ".ts", ".json", ".toml", ".yaml", ".yml", ".sh"]:
                    icon, cat = "⚙", "Code"
                elif ext in [".zip", ".tar", ".gz", ".xz", ".7z", ".zst"]:
                    icon, cat = "📦", "Archiv"
                else:
                    icon, cat = "📄", "Datei"

                disp_path = line
                if line.startswith(home):
                    disp_path = "~" + line[len(home):]

                results.append({
                    "id": -1,
                    "name": basename,
                    "description": f"{cat} • {disp_path}",
                    "exec": f"cmd:xdg-open {shlex.quote(line)}",
                    "file": line,
                    "icon": icon,
                    "category": cat,
                })
    except Exception:
        pass
    return results
