"""
BalonixOS Settings 2.0 — Kategorien-Registry

Hier ist die Informationsarchitektur an EINER Stelle definiert:
4 Bereiche, 9 Kategorien, Startseite zuerst.

Eine neue Kategorie = eine Zeile hier + eine Datei in `pages/`.
Routing, Sidebar, Suche und Deep-Links greifen automatisch.
"""

# Bereich → Kategorien (Reihenfolge = Anzeige-Reihenfolge)
AREAS = [
    ("area.start", ["home"]),
    ("area.personal", ["appearance", "desktop", "devices", "audio"]),
    ("area.connectivity", ["network"]),
    ("area.software", ["apps", "ai"]),
    ("area.system", ["privacy", "system", "region"]),
]

# Kategorie-Definition
#   icon     — Symbolischer Icon-Name (Adwaita-Icon-Theme)
#   module   — Python-Modul in `pages/` (ohne `.py`)
#   domain   — Backend-Domain, die beim Betreten geladen wird
#   keywords — Suchbegriffe (deutsch + englisch), unabhängig vom Titel
CATEGORIES = {
    "home": {
        "icon": "go-home-symbolic",
        "module": "home",
        "domain": None,          # nutzt den Vollstatus
        "keywords": ["start", "home", "übersicht", "overview", "update", "status"],
    },
    "appearance": {
        "icon": "preferences-desktop-appearance-symbolic",
        "module": "appearance",
        "domain": "theme",
        "keywords": ["design", "theme", "farbe", "color", "matugen", "schrift", "font",
                     "hintergrund", "wallpaper", "cursor", "hell", "dunkel", "dark", "light"],
    },
    "desktop": {
        "icon": "preferences-desktop-symbolic",
        "module": "desktop",
        "domain": "niriLayout",
        "keywords": ["niri", "fenster", "window", "gaps", "layout", "leiste", "bar",
                     "benachrichtigung", "notification", "dnd", "fokus", "tastenkürzel", "shortcut"],
    },
    "devices": {
        "icon": "video-display-symbolic",
        "module": "devices",
        "domain": "display",
        "keywords": ["monitor", "bildschirm", "display", "auflösung", "resolution", "skalierung",
                     "scale", "hz", "nachtlicht", "night light", "maus", "mouse", "touchpad",
                     "tablet", "stift", "stylus", "tastatur", "keyboard"],
    },
    "audio": {
        "icon": "audio-volume-high-symbolic",
        "module": "audio",
        "domain": "audio",
        "keywords": ["sound", "klang", "audio", "lautstärke", "volume", "mikrofon", "microphone",
                     "surround", "hrtf", "pipewire", "latenz", "latency", "clickclick"],
    },
    "network": {
        "icon": "network-wireless-symbolic",
        "module": "network",
        "domain": "wifi",
        "keywords": ["wlan", "wifi", "netzwerk", "network", "bluetooth", "vpn", "wireguard",
                     "ssh", "drucker", "printer", "cups", "ip", "dns"],
    },
    "apps": {
        "icon": "application-x-executable-symbolic",
        "module": "apps",
        "domain": "applications",
        "keywords": ["apps", "pakete", "packages", "nix", "nixpkgs", "flatpak", "browser",
                     "terminal", "dateimanager", "file manager", "standard"],
    },
    "ai": {
        "icon": "avatar-default-symbolic",
        "module": "ai",
        "domain": "ai",
        "keywords": ["balo", "ki", "ai", "llm", "modell", "model", "persona", "mcp",
                     "talente", "talents", "index", "wissen", "knowledge", "kalender", "notizen"],
    },
    "privacy": {
        "icon": "security-high-symbolic",
        "module": "privacy",
        "domain": "privacy",
        "keywords": ["datenschutz", "privacy", "sicherheit", "security", "firewall",
                     "berechtigung", "permission", "luks", "verschlüsselung", "secrets", "sandbox"],
    },
    "system": {
        "icon": "emblem-system-symbolic",
        "module": "system",
        "domain": "nixos",
        "keywords": ["system", "update", "generation", "rollback", "kernel", "hardware",
                     "cpu", "gpu", "energie", "power", "speicher", "storage", "btrfs", "sitzung"],
    },
    "region": {
        "icon": "preferences-desktop-locale-symbolic",
        "module": "region",
        "domain": "locale",
        "keywords": ["sprache", "language", "deutsch", "english", "region", "zeitzone",
                     "timezone", "uhrzeit", "clock", "barrierefreiheit", "accessibility"],
    },
}

# Legacy-Routen: alte `--page=<id>`-Aufrufe bleiben gültig.
# (RadialMenu, audio.ts, privacy.ts, Session-Restore, DDC-Slider …)
ALIASES = {
    "niri": "desktop",
    "notifications": "desktop",
    "shortcuts": "desktop",
    "input": "devices",
    "display": "devices",
    "printers": "network",
    "vpn": "network",
    "vpnRemote": "network",
    "hardware": "system",
}


def resolve(route: str) -> str:
    if not route:
        return "home"
    route = route.strip().lower()
    if route in CATEGORIES:
        return route
    return ALIASES.get(route, "home")


def area_of(cat_id: str) -> str:
    for area_key, cats in AREAS:
        if cat_id in cats:
            return area_key
    return "nav.system"


def all_categories() -> list[str]:
    return [c for _, cats in AREAS for c in cats]
