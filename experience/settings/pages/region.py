"""Sprache & Region — Sprache, Region, Uhrzeit, Barrierefreiheit."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, entry, info, select, switch

LANGUAGES = [("de", "Deutsch"), ("en", "English")]

REGIONS = [
    ("de_DE.UTF-8", "Deutschland"),
    ("de_AT.UTF-8", "Österreich"),
    ("de_CH.UTF-8", "Schweiz"),
    ("en_GB.UTF-8", "United Kingdom"),
    ("en_US.UTF-8", "United States"),
]

TIMEZONES = [
    "Europe/Berlin",
    "Europe/Vienna",
    "Europe/Zurich",
    "Europe/London",
    "Europe/Paris",
    "UTC",
]


def _loc(s):
    return s.get("locale") or {}


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "locale")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    language = Section(
        "p.region.language.title",
        description="p.region.language.description",
        rows=[
            select("lang", "p.region.language.label",
                   options=LANGUAGES,
                   value=lambda s: _loc(s).get("language"),
                   action="locale_set_field",
                   args=lambda s, v: ("language", v),
                   icon="preferences-desktop-locale-symbolic"),
            info("tz", "p.region.language.timezone",
                 value=lambda s: str(_loc(s).get("timezone") or "Europe/Berlin"),
                 mono=True,
                 icon="preferences-system-time-symbolic"),
        ],
    )

    accessibility = Section(
        "p.region.a11y.title",
        description="p.region.a11y.description",
        rows=[
            switch("contrast", "p.region.a11y.contrast",
                   value=lambda s: bool(_loc(s).get("high_contrast")),
                   action="locale_set_field",
                   args=lambda s, v: ("high_contrast", "true" if v else "false"),
                   icon="preferences-desktop-accessibility-symbolic"),
            switch("large-text", "p.region.a11y.large",
                   value=lambda s: bool(_loc(s).get("large_text")),
                   action="locale_set_field",
                   args=lambda s, v: ("large_text", "true" if v else "false")),
            switch("reduce-motion", "p.region.a11y.motion",
                   description="p.region.a11y.motion.description",
                   value=lambda s: bool(_loc(s).get("reduce_motion")),
                   action="locale_set_field",
                   args=lambda s, v: ("reduce_motion", "true" if v else "false")),
        ],
    )

    # ── Kalender & Notizen ──────────────────────────────────────────────────
    cal_rows = [
        button("cal-sync", "p.region.calendar.sync",
               label="p.region.calendar.sync.label",
               action="calendar_sync_now",
               icon="view-refresh-symbolic"),
        button("notes-sync", "p.region.calendar.notes_sync",
               label="p.region.calendar.notes_sync.label",
               action="notes_sync_now",
               icon="view-refresh-symbolic"),
        entry("cal-add", "p.region.calendar.add",
              placeholder="p.region.calendar.add.placeholder",
              action="calendar_add_source",
              args=lambda s, v: _calendar_args(v),
              label="p.region.calendar.add.label",
              icon="appointment-new-symbolic"),
        button("cal-open", "p.region.calendar.open",
               label="p.region.calendar.open.label",
               action="open_balonix_space",
               args=("calendar",),
               icon="x-office-calendar-symbolic"),
        button("notes-open", "p.region.calendar.notes",
               label="p.region.calendar.notes.label",
               action="open_balonix_space",
               args=("notes",),
               icon="x-office-document-symbolic"),
    ]
    sources = (status.get("dnd") or {}).get("syncSources") or []
    if sources:
        for src in sources:
            if not isinstance(src, dict) or not src.get("id"):
                continue
            sid = str(src["id"])
            name = str(src.get("name") or sid)
            provider = str(src.get("provider") or "ical")
            last_st = str(src.get("lastStatus") or "—")
            url = str(src.get("url") or "")
            desc = f"{provider} · {last_st}" + (f" · {url[:50]}" if url else "")
            cal_rows.append(
                button(f"cal-src-{sid}", name,
                       label=tr("p.region.calendar.remove.label"),
                       description=desc,
                       action="calendar_remove_source",
                       args=lambda s, v, i=sid: (i,),
                       style="destructive-action",
                       icon="user-trash-symbolic",
                       literal=True)
            )
    else:
        cal_rows.append(info("cal-sources-none", "p.region.calendar.sources_none", value="—"))

    calendar = Section(
        "p.region.calendar.title",
        description="p.region.calendar.description",
        rows=cal_rows,
    )

    for section in (language, accessibility, calendar):
        root.append(section.build(status, ctx))
    return root


def _calendar_args(value):
    """Argumente für `calendar_add_source(name, url, color, provider, user, token)`.

    Ein Feld statt sechs: die Eingabe ist die Kalender-Adresse. Name und Anbieter
    werden daraus abgeleitet, Benutzer/Token bleiben leer — genau das, was eine
    öffentliche ICS-Adresse braucht.
    """
    url = str(value).strip()
    host = url.split("://", 1)[-1].split("/")[0] or "kalender"
    name = host.split(".")[0].replace("-", " ").replace("_", " ").strip().title() or "Kalender"
    lowered = url.casefold()
    provider = "caldav" if ("caldav" in lowered or "nextcloud" in lowered) else "ical"
    return (name, url, "#3584e4", provider, "", "")
