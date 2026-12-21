"""Pure Python timezone catalog, i18n strings, and tab lookup for Balonix Uhr."""

from __future__ import annotations

import json
import os
import unicodedata

TAB_ALIASES = {
    "timer": "timer",
    "countdown": "timer",
    "pomodoro": "pomodoro",
    "fokus": "pomodoro",
    "focus": "pomodoro",
    "alarm": "alarm",
    "wecker": "alarm",
    "alarms": "alarm",
    "stopwatch": "stopwatch",
    "stoppuhr": "stopwatch",
    "world": "world",
    "weltuhr": "world",
    "worldclock": "world",
    "clock": "timer",
}

CURATED_TIMEZONES = [
    ("Europe/Berlin", "Berlin"),
    ("Europe/Zurich", "Zürich"),
    ("Europe/Vienna", "Wien"),
    ("Europe/London", "London"),
    ("Europe/Paris", "Paris"),
    ("Europe/Madrid", "Madrid"),
    ("Europe/Rome", "Rom"),
    ("Europe/Amsterdam", "Amsterdam"),
    ("Europe/Stockholm", "Stockholm"),
    ("Europe/Athens", "Athen"),
    ("America/New_York", "New York"),
    ("America/Chicago", "Chicago"),
    ("America/Los_Angeles", "Los Angeles"),
    ("America/Sao_Paulo", "São Paulo"),
    ("Asia/Tokyo", "Tokio"),
    ("Asia/Seoul", "Seoul"),
    ("Asia/Shanghai", "Shanghai"),
    ("Asia/Dubai", "Dubai"),
    ("Asia/Kolkata", "Mumbai"),
    ("Australia/Sydney", "Sydney"),
]

# Major cities that do not have their own IANA zone name (or have localized names)
CITY_ALIASES: list[tuple[str, str, tuple[str, ...]]] = [
    # Deutschland, Österreich, Schweiz
    ("Europe/Berlin", "München", ("munich", "muenchen")),
    ("Europe/Berlin", "Hamburg", ()),
    ("Europe/Berlin", "Frankfurt", ("frankfurt am main",)),
    ("Europe/Berlin", "Köln", ("cologne", "koeln")),
    ("Europe/Berlin", "Stuttgart", ()),
    ("Europe/Berlin", "Düsseldorf", ("duesseldorf",)),
    ("Europe/Berlin", "Leipzig", ()),
    ("Europe/Berlin", "Dresden", ()),
    ("Europe/Berlin", "Hannover", ("hanover",)),
    ("Europe/Berlin", "Nürnberg", ("nuremberg", "nuernberg")),
    ("Europe/Zurich", "Genf", ("geneva", "geneve")),
    ("Europe/Zurich", "Basel", ()),
    ("Europe/Zurich", "Bern", ()),
    ("Europe/Vienna", "Wien", ("vienna",)),
    ("Europe/Vienna", "Salzburg", ()),
    ("Europe/Vienna", "Graz", ()),
    ("Europe/Vienna", "Innsbruck", ()),
    # Europa
    ("Europe/Rome", "Rom", ("rome", "roma")),
    ("Europe/Rome", "Mailand", ("milan", "milano")),
    ("Europe/Rome", "Venedig", ("venice", "venezia")),
    ("Europe/Rome", "Florenz", ("florence", "firenze")),
    ("Europe/Rome", "Neapel", ("naples", "napoli")),
    ("Europe/Madrid", "Barcelona", ()),
    ("Europe/Madrid", "Valencia", ()),
    ("Europe/Madrid", "Sevilla", ("seville",)),
    ("Europe/Lisbon", "Lissabon", ("lisbon", "lisboa")),
    ("Europe/Lisbon", "Porto", ()),
    ("Europe/London", "Manchester", ()),
    ("Europe/London", "Edinburgh", ()),
    ("Europe/London", "Birmingham", ()),
    ("Europe/London", "Glasgow", ()),
    ("Europe/Paris", "Lyon", ()),
    ("Europe/Paris", "Marseille", ()),
    ("Europe/Paris", "Nizza", ("nice",)),
    ("Europe/Amsterdam", "Rotterdam", ()),
    ("Europe/Brussels", "Brüssel", ("brussels", "bruxelles")),
    ("Europe/Brussels", "Antwerpen", ("antwerp",)),
    ("Europe/Athens", "Athen", ("athens",)),
    ("Europe/Warsaw", "Warschau", ("warsaw",)),
    ("Europe/Warsaw", "Krakau", ("krakow",)),
    ("Europe/Prague", "Prag", ("prague", "praha")),
    ("Europe/Copenhagen", "Kopenhagen", ("copenhagen",)),
    ("Europe/Stockholm", "Göteborg", ("gothenburg",)),
    ("Europe/Moscow", "Moskau", ("moscow",)),
    ("Europe/Moscow", "St. Petersburg", ("sankt petersburg", "saint petersburg")),
    # Asien & Ozeanien
    ("Asia/Tokyo", "Tokio", ("tokyo",)),
    ("Asia/Tokyo", "Osaka", ()),
    ("Asia/Tokyo", "Kyoto", ()),
    ("Asia/Tokyo", "Yokohama", ()),
    ("Asia/Tokyo", "Nagoya", ()),
    ("Asia/Tokyo", "Sapporo", ()),
    ("Asia/Tokyo", "Fukuoka", ()),
    ("Asia/Tokyo", "Kobe", ()),
    ("Asia/Seoul", "Busan", ()),
    ("Asia/Shanghai", "Peking", ("beijing",)),
    ("Asia/Shanghai", "Shenzhen", ()),
    ("Asia/Shanghai", "Guangzhou", ()),
    ("Asia/Shanghai", "Chengdu", ()),
    ("Asia/Hong_Kong", "Hongkong", ("hong kong",)),
    ("Asia/Taipei", "Taipeh", ("taipei",)),
    ("Asia/Kolkata", "Neu-Delhi", ("new delhi", "delhi")),
    ("Asia/Kolkata", "Bangalore", ("bengaluru",)),
    ("Asia/Singapore", "Singapur", ("singapore",)),
    ("Asia/Bangkok", "Bangkok", ()),
    ("Asia/Jakarta", "Jakarta", ()),
    ("Asia/Kuala_Lumpur", "Kuala Lumpur", ()),
    ("Asia/Manila", "Manila", ()),
    ("Asia/Ho_Chi_Minh", "Ho-Chi-Minh-Stadt", ("saigon", "ho chi minh")),
    ("Asia/Bangkok", "Hanoi", ()),
    ("Asia/Dubai", "Abu Dhabi", ()),
    ("Asia/Qatar", "Doha", ()),
    ("Asia/Riyadh", "Riad", ("riyadh",)),
    ("Asia/Jerusalem", "Tel Aviv", ()),
    ("Australia/Sydney", "Melbourne", ()),
    ("Australia/Brisbane", "Brisbane", ()),
    ("Australia/Perth", "Perth", ()),
    ("Pacific/Auckland", "Auckland", ()),
    ("Pacific/Auckland", "Wellington", ()),
    # Amerika & Afrika
    ("America/Los_Angeles", "San Francisco", ()),
    ("America/Los_Angeles", "Seattle", ()),
    ("America/Los_Angeles", "Las Vegas", ()),
    ("America/Los_Angeles", "San Diego", ()),
    ("America/New_York", "Miami", ()),
    ("America/New_York", "Boston", ()),
    ("America/New_York", "Washington D.C.", ("washington",)),
    ("America/New_York", "Atlanta", ()),
    ("America/New_York", "Philadelphia", ()),
    ("America/Chicago", "Dallas", ()),
    ("America/Chicago", "Houston", ()),
    ("America/Chicago", "Austin", ()),
    ("America/Toronto", "Montreal", ()),
    ("America/Toronto", "Ottawa", ()),
    ("America/Edmonton", "Calgary", ()),
    ("America/Sao_Paulo", "Rio de Janeiro", ("rio",)),
    ("America/Sao_Paulo", "Brasília", ("brasilia",)),
    ("America/Argentina/Buenos_Aires", "Buenos Aires", ()),
    ("America/Mexico_City", "Mexiko-Stadt", ("mexico city",)),
    ("Pacific/Honolulu", "Honolulu", ()),
    ("Africa/Johannesburg", "Kapstadt", ("cape town",)),
    ("Africa/Cairo", "Kairo", ("cairo",)),
    ("Africa/Casablanca", "Marrakesch", ("marrakech",)),
]

STRINGS = {
    "de": {
        "app_title": "Balonix Uhr",
        "tab_timer": "Timer",
        "tab_pomodoro": "Fokus",
        "tab_alarm": "Wecker",
        "tab_stopwatch": "Stoppuhr",
        "tab_world": "Weltuhr",
        "alert_active": "Signal aktiv in Balonix Uhr",
        "alert_dismiss": "Ton aus / OK",
        "alert_snooze": "+5 Min Schlummern",
        "new_timer": "Neuer Timer",
        "presets": "Schnellwahl",
        "hours": "Std",
        "minutes": "Min",
        "seconds": "Sek",
        "timer_name_ph": "Bezeichnung (z. B. Kaffee, Render, Pause)…",
        "start_timer": "Timer starten",
        "running_timers": "Aktive Timer",
        "no_timers": "Noch kein Timer gestartet. Wähle oben ein Preset oder eigene Dauer.",
        "system_timers": "Aktive Balo-Systemtimer",
        "pause": "Pause",
        "resume": "Weiter",
        "reset": "Reset",
        "cancel": "Abbrechen",
        "done": "Fertig",
        "finished_at": "Endet um",
        "pomo_work": "Fokus",
        "pomo_short": "Kurze Pause",
        "pomo_long": "Lange Pause",
        "pomo_cycle": "Einheit",
        "pomo_skip": "Überspringen",
        "pomo_duration": "Fokus-Dauer",
        "pomo_dnd": "Fokus-DND (Bitte nicht stören)",
        "new_alarm": "Neuer Wecker",
        "alarm_label_ph": "Name (z. B. Aufstehen, Stand-up, Feierabend)…",
        "alarm_add": "+ Wecker anlegen",
        "alarms_list": "Gespeicherte Wecker",
        "no_alarms": "Noch kein Wecker angelegt.",
        "alarm_once": "Einmalig",
        "alarm_daily": "Täglich",
        "alarm_on": "Aktiv",
        "alarm_off": "Aus",
        "sw_start": "Start",
        "sw_stop": "Stopp",
        "sw_lap": "Runde",
        "sw_reset": "Zurücksetzen",
        "sw_copy": "Runden kopieren",
        "sw_copied": "Kopiert!",
        "sw_laps": "Rundenzeiten",
        "sw_empty": "Starte die Stoppuhr und tippe »Runde« für Zwischenzeiten.",
        "sw_fastest": "Schnellste",
        "sw_slowest": "Langsamste",
        "world_local": "Lokale Systemzeit",
        "world_add_ph": "Stadt oder Zeitzone suchen (z. B. Tokio, Osaka, New York, Europe/Paris)…",
        "world_add_btn": "+ Hinzufügen",
        "world_no_match": "Kein passender Ort gefunden — versuche z. B. Osaka, London, New York oder Europe/Paris.",
        "world_clocks": "Weltuhr-Orte",
        "world_today": "Heute",
        "world_tomorrow": "Morgen",
        "world_yesterday": "Gestern",
    },
    "en": {
        "app_title": "Balonix Clock",
        "tab_timer": "Timer",
        "tab_pomodoro": "Focus",
        "tab_alarm": "Alarms",
        "tab_stopwatch": "Stopwatch",
        "tab_world": "World Clock",
        "alert_active": "Alert active in Balonix Clock",
        "alert_dismiss": "Silence / OK",
        "alert_snooze": "+5 Min Snooze",
        "new_timer": "New Timer",
        "presets": "Quick Presets",
        "hours": "Hrs",
        "minutes": "Min",
        "seconds": "Sec",
        "timer_name_ph": "Label (e.g. Coffee, Render, Break)…",
        "start_timer": "Start Timer",
        "running_timers": "Active Timers",
        "no_timers": "No active timers yet. Pick a preset or set a custom duration above.",
        "system_timers": "Active Balo System Timers",
        "pause": "Pause",
        "resume": "Resume",
        "reset": "Reset",
        "cancel": "Cancel",
        "done": "Done",
        "finished_at": "Ends at",
        "pomo_work": "Focus",
        "pomo_short": "Short Break",
        "pomo_long": "Long Break",
        "pomo_cycle": "Cycle",
        "pomo_skip": "Skip Phase",
        "pomo_duration": "Focus Length",
        "pomo_dnd": "Focus DND (Do Not Disturb)",
        "new_alarm": "New Alarm",
        "alarm_label_ph": "Label (e.g. Wake up, Stand-up, Wrap up)…",
        "alarm_add": "+ Add Alarm",
        "alarms_list": "Saved Alarms",
        "no_alarms": "No alarms configured yet.",
        "alarm_once": "Once",
        "alarm_daily": "Every day",
        "alarm_on": "Enabled",
        "alarm_off": "Off",
        "sw_start": "Start",
        "sw_stop": "Stop",
        "sw_lap": "Lap",
        "sw_reset": "Reset",
        "sw_copy": "Copy Laps",
        "sw_copied": "Copied!",
        "sw_laps": "Recorded Laps",
        "sw_empty": "Start the stopwatch and press »Lap« to record splits.",
        "sw_fastest": "Fastest",
        "sw_slowest": "Slowest",
        "world_local": "Local System Time",
        "world_add_ph": "Search city or timezone (e.g. Tokyo, Osaka, New York, Europe/Paris)…",
        "world_add_btn": "+ Add",
        "world_no_match": "No matching city found — try e.g. Osaka, London, New York, or Europe/Paris.",
        "world_clocks": "World Clocks",
        "world_today": "Today",
        "world_tomorrow": "Tomorrow",
        "world_yesterday": "Yesterday",
    },
}

WEEKDAYS_SHORT = {
    "de": ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
    "en": ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
}

GERMAN_DAYS_FULL = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"]
GERMAN_MONTHS_FULL = [
    "Januar", "Februar", "März", "April", "Mai", "Juni",
    "Juli", "August", "September", "Oktober", "November", "Dezember",
]


def _norm_search(text: str) -> str:
    s = text.strip().lower().replace("_", " ").replace("-", " ").replace("ß", "ss")
    return "".join(
        ch for ch in unicodedata.normalize("NFKD", s) if not unicodedata.combining(ch)
    )


def resolve_tab(raw: str | None) -> str:
    if not raw:
        return "timer"
    return TAB_ALIASES.get(raw.strip().lower(), "timer")


def get_ui_lang() -> str:
    try:
        path = os.path.join(os.path.expanduser("~"), ".config", "balonix", "locale.json")
        with open(path, "r", encoding="utf-8") as fh:
            data = json.loads(fh.read())
        return "en" if data.get("language") == "en" else "de"
    except Exception:
        return "de"


def find_tz_matches(query: str, all_tzs: list[str] | tuple[str, ...]) -> list[tuple[str, str]]:
    q = _norm_search(query)
    if len(q) < 2:
        return []

    scored: list[tuple[int, str, str]] = []
    seen: set[tuple[str, str]] = set()

    def _add_candidate(score: int, tz: str, city: str) -> None:
        key = (tz, _norm_search(city))
        if key in seen:
            return
        seen.add(key)
        scored.append((score, tz, city))

    for tz, city, aliases in CITY_ALIASES:
        c_norm = _norm_search(city)
        tz_norm = _norm_search(tz)
        alias_norms = [_norm_search(a) for a in aliases]
        if c_norm == q or any(a == q for a in alias_norms):
            _add_candidate(0, tz, city)
        elif c_norm.startswith(q) or any(a.startswith(q) for a in alias_norms):
            _add_candidate(1, tz, city)
        elif q in c_norm or any(q in a for a in alias_norms) or q in tz_norm:
            _add_candidate(2, tz, city)

    for tz, city in CURATED_TIMEZONES:
        c_norm = _norm_search(city)
        tz_norm = _norm_search(tz)
        if c_norm == q:
            _add_candidate(0, tz, city)
        elif c_norm.startswith(q):
            _add_candidate(1, tz, city)
        elif q in c_norm or q in tz_norm:
            _add_candidate(2, tz, city)

    for tz in all_tzs:
        tz_norm = _norm_search(tz)
        if q in tz_norm:
            city = tz.split("/")[-1].replace("_", " ")
            city_norm = _norm_search(city)
            score = 1 if city_norm.startswith(q) else 3
            _add_candidate(score, tz, city)

    scored.sort(key=lambda item: (item[0], item[2].lower(), item[1].lower()))
    return [(tz, city) for _score, tz, city in scored[:8]]
