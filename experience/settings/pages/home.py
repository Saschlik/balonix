"""
Startseite — beantwortet drei Fragen:
    Läuft alles?  ·  Gibt es etwas zu tun?  ·  Wo war ich zuletzt?

Alle Werte kommen aus dem echten Backend-Status (20 Domains, ein Aufruf).
Keine Platzhalter, keine erfundenen Zahlen: fehlt ein Wert, steht „—“ da.
"""

import datetime

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import backend
import tokens as T
from i18n import tr
from widgets import Card, ChipRow, GridSection, NavCard, PillChip, Section, StatCard


def _num(value, suffix="", digits=0, dash="—"):
    if value is None or value == "":
        return dash
    try:
        num = float(value)
    except (TypeError, ValueError):
        return f"{value}{suffix}"
    if digits:
        return f"{num:.{digits}f}{suffix}"
    return f"{int(round(num))}{suffix}"


def _greeting() -> str:
    hour = datetime.datetime.now().hour
    if 5 <= hour < 11:
        return tr("home.greeting.morning")
    if 11 <= hour < 18:
        return tr("home.greeting.day")
    if 18 <= hour < 23:
        return tr("home.greeting.evening")
    return tr("home.greeting.night")


def _hero(status) -> Gtk.Widget:
    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["sm"])

    greet = Gtk.Label(label=_greeting(), xalign=0)
    greet.add_css_class("b-display")
    box.append(greet)

    ident = status.get("osIdentity") or {}
    nixos = status.get("nixos") or {}
    os_name = str(ident.get("os_name", "BalonixOS")).split(" (")[0]
    cur_gen = nixos.get("current_generation")
    if cur_gen is not None:
        gen_n = cur_gen
    else:
        raw_gen = str(nixos.get("generation") or "").strip()
        gen_n = raw_gen[4:].strip() if raw_gen.startswith("Gen ") else raw_gen
    parts = [os_name]
    if gen_n:
        parts.append(tr("home.generation", n=gen_n))
    if ident.get("kernel"):
        parts.append(str(ident["kernel"]))
    if ident.get("hostname"):
        parts.append(str(ident["hostname"]))

    meta = Gtk.Label(label="  ·  ".join(parts), xalign=0)
    meta.add_css_class("caption")
    meta.add_css_class("dim-label")
    box.append(meta)
    return box


def _update_card(window, status=None) -> Gtk.Widget:
    """Prüfen ist lesend; Bauen löst die deklarative Systemübernahme per Polkit aus."""
    reb = (status or {}).get("rebuild") or {}
    pending = reb.get("pending") or []
    initial_sub = (
        tr("home.update.changes", n=len(pending)) if pending else tr("home.update.unknown")
    )
    card = Card(tr("home.update.title"), initial_sub)

    row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=T.SPACE["sm"])
    row.set_margin_top(T.SPACE["sm"])

    check_btn = Gtk.Button(label=tr("home.update.check"))
    check_btn.set_valign(Gtk.Align.CENTER)
    build_btn = Gtk.Button(label=tr("home.update.build"))
    build_btn.add_css_class("suggested-action")

    def _sync_build_btn(current):
        r = (current or {}).get("rebuild") or {}
        st = (r.get("state") or {}).get("state")
        can_build = st not in ("running", "unavailable")
        build_btn.set_sensitive(can_build)
        if st == "running":
            build_btn.set_tooltip_text(tr("p.system.apply.running"))
        elif st == "unavailable":
            build_btn.set_tooltip_text(tr("p.system.apply.unavailable"))
        else:
            build_btn.set_tooltip_text(tr("p.system.apply.start.description"))

    _sync_build_btn(status)
    window.live_bind(_sync_build_btn)
    build_btn.connect("clicked", lambda _b: window.act("rebuild_start"))

    def on_checked(info):
        if not isinstance(info, dict) or info.get("error"):
            card.subtitle.set_text(str((info or {}).get("error", "—")))
            return
        behind = info.get("behind") or 0
        dirty = info.get("dirty") or 0
        lock_age = info.get("lock_age_days")
        if info.get("os_update_available") and info.get("update_mode") == "2-layer-remote":
            lead = tr("home.update.os_available")
        elif behind:
            lead = tr("home.update.behind", n=behind)
        else:
            lead = tr("home.update.uptodate")
        parts = [lead]
        if dirty > 0:
            parts.append(tr("home.update.dirty", n=dirty))
        if lock_age is not None:
            parts.append(tr("home.update.lock_age", days=lock_age))
        card.subtitle.set_text("  ·  ".join(parts))

    check_btn.connect("clicked", lambda _b: backend.update_check(on_checked))

    row.append(check_btn)
    row.append(build_btn)
    card.append_content(row)
    return card


def _status_grid(window, status) -> Gtk.Widget:
    hw = status.get("hardware") or {}
    audio = status.get("audio") or {}
    wifi = status.get("wifi") or {}
    bt = status.get("bluetooth") or {}
    storage = status.get("storage") or {}

    # Lautstärke kommt als Anteil 0.0–1.0, nicht als Prozentwert.
    muted = bool(audio.get("volume_muted", audio.get("volumeMuted")))
    volume_text = "—"
    if audio.get("volume") is not None:
        try:
            volume_text = f"{_fmt_int(float(audio['volume']) * 100)} %"
        except (TypeError, ValueError):
            volume_text = "—"
    if muted:
        volume_text = tr("common.mute")

    mounts = storage.get("mounts") or []
    root_mount = mounts[0] if mounts else {}
    free = root_mount.get("avail") or root_mount.get("available")

    # WLAN aus → `ssid` ist der String "Off". Dann Ethernet zeigen, nicht "Off".
    ssid = str(wifi.get("ssid") or "")
    eth_ip = ""
    for iface in wifi.get("ethernet") or []:
        if isinstance(iface, dict) and str(iface.get("state", "")).upper() == "UP":
            eth_ip = str(iface.get("address") or "")
            break
    if ssid and ssid.lower() not in ("off", "false", "disabled"):
        net_value, net_detail = ssid, str(wifi.get("ip") or "")
    elif eth_ip:
        net_value, net_detail = tr("common.ethernet"), eth_ip.split("/")[0]
    else:
        net_value, net_detail = "—", ""

    connected = any(
        d.get("connected") for d in (bt.get("pairedDevices") or []) if isinstance(d, dict)
    )
    device = bt.get("device")
    device_text = device if isinstance(device, str) and device else "—"
    if connected:
        bt_detail = tr("common.connected")
    elif bt.get("enabled"):
        bt_detail = tr("common.disconnected")
    else:
        bt_detail = tr("common.off")

    def _cpu_detail(hw_now):
        util = _num(hw_now.get("cpu_util_pct"), " %", dash="")
        if not util and hw_now.get("cpuLoad") not in (None, ""):
            util = f"Load {hw_now.get('cpuLoad')}"
        return " · ".join(
            x for x in [util, _num(hw_now.get("cpu_power_w"), " W", dash="")] if x
        )

    def _default_sink_name(audio_now):
        sinks = audio_now.get("sinks") or []
        for s in sinks:
            if isinstance(s, dict) and (s.get("is_default") or s.get("default")) and s.get("name"):
                return str(s["name"])
        for s in sinks:
            if isinstance(s, dict) and s.get("name"):
                return str(s["name"])
        return ""

    cards = [
        StatCard(tr("stat.cpu"),
                 _num(hw.get("cpu_temp_c"), " °C"),
                 _cpu_detail(hw),
                 on_click=lambda: window.navigate("system"),
                 icon="processor-symbolic"),
        StatCard(tr("stat.gpu"),
                 _num(hw.get("gpu_temp_c"), " °C"),
                 " · ".join(
                     x for x in [
                         _num(hw.get("gpu_util_pct"), " %", dash=""),
                         str(hw.get("gpuName") or ""),
                     ] if x
                 ),
                 on_click=lambda: window.navigate("system"),
                 icon="video-card-symbolic"),
        StatCard(tr("stat.volume"), volume_text,
                 _default_sink_name(audio)[:28],
                 on_click=lambda: window.navigate("audio"),
                 icon="audio-volume-high-symbolic"),
        StatCard(tr("stat.network"), net_value, net_detail,
                 on_click=lambda: window.navigate("network"),
                 icon="network-wireless-symbolic"),
        StatCard(tr("stat.storage"), free or "—",
                 " · ".join(x for x in [str(root_mount.get("fstype") or ""),
                                        str(root_mount.get("size") or "")] if x),
                 on_click=lambda: window.navigate("system"),
                 icon="drive-harddisk-symbolic"),
        StatCard(tr("stat.bluetooth"), device_text, bt_detail,
                 on_click=lambda: window.navigate("network"),
                 icon="bluetooth-symbolic"),
    ]

    # ── Live-Bindungen ────────────────────────────────────────────────────
    # Der Vollstatus kostet ~1,8 s — diese vier Kacheln hängen deshalb am
    # billigen Pfad (live.py: wpctl, /proc, /sys). Kein Neuaufbau der Seite.
    def _live_volume(s):
        a = s.get("audio") or {}
        if a.get("volume_muted", a.get("volumeMuted")):
            return tr("common.mute")
        value = a.get("volume")
        if value is None:
            return "—"
        try:
            return f"{_fmt_int(float(value) * 100)} %"
        except (TypeError, ValueError):
            return "—"

    def _live_cpu_value(s):
        return _num((s.get("hardware") or {}).get("cpu_temp_c"), " °C")

    def _live_cpu_detail(s):
        return _cpu_detail(s.get("hardware") or {})

    def _live_storage(s):
        mount = ((s.get("storage") or {}).get("mounts") or [{}])[0]
        return mount.get("avail") or mount.get("available") or "—"

    def _live_storage_detail(s):
        mount = ((s.get("storage") or {}).get("mounts") or [{}])[0]
        return " · ".join(x for x in [str(mount.get("fstype") or ""),
                                      str(mount.get("size") or "")] if x)

    def _live_net(s):
        live_net = s.get("netLive") or {}
        # Profilnamen wie „Wired connection 1“ sind technisch — Ethernet
        # bleibt sprachlich „Ethernet / Ethernet“.
        if str(live_net.get("type", "")).endswith("ethernet"):
            return tr("common.ethernet")
        if live_net.get("value"):
            return str(live_net["value"])
        net = s.get("wifi") or {}
        ssid_now = str(net.get("ssid") or "")
        if ssid_now and ssid_now.lower() not in ("off", "false", "disabled"):
            return ssid_now
        for iface in net.get("ethernet") or []:
            if isinstance(iface, dict) and str(iface.get("state", "")).upper() == "UP":
                return tr("common.ethernet")
        return "—"

    def _live_net_detail(s):
        live_net = s.get("netLive") or {}
        if live_net.get("detail"):
            return str(live_net["detail"])
        net = s.get("wifi") or {}
        return str(net.get("ip") or "")

    window.live_bind(lambda s: cards[0].set_value(_live_cpu_value(s)))
    window.live_bind(lambda s: cards[0].set_detail(_live_cpu_detail(s)))
    window.live_bind(lambda s: cards[2].set_value(_live_volume(s)))
    window.live_bind(lambda s: cards[3].set_value(_live_net(s)))
    window.live_bind(lambda s: cards[3].set_detail(_live_net_detail(s)))
    window.live_bind(lambda s: cards[4].set_value(_live_storage(s)))
    window.live_bind(lambda s: cards[4].set_detail(_live_storage_detail(s)))

    return GridSection("home.status.title", cards, description="home.status.subtitle")


def _recent(window, status) -> Gtk.Widget:
    """Ledger in zwei Zonen: was der Mensch änderte (Rebuild) und was live ist."""
    ledger = status.get("ledger") or {}
    files = [str(f) for f in (ledger.get("changedFiles") or [])]
    live = ledger.get("liveFiles") or []

    if not files:
        rows: list[dict] = [
            {
                "kind": "info",
                "key": "recent-clean",
                "title": "home.recent.empty",
                "value": "",
                "icon": "object-select-symbolic",
            }
        ]
    else:
        rows = [
            {
                "kind": "info",
                "key": f"recent-{i}",
                "title": path.rsplit("/", 1)[-1],
                "value": path,
                "literal": True,
                "mono": True,
                "icon": "text-x-generic-symbolic",
            }
            for i, path in enumerate(files[:6])
        ]
        rows.append(
            {
                "kind": "button",
                "key": "recent-rollback",
                "title": "home.recent.rollback.title",
                "description": "home.recent.rollback.description",
                "label": "home.recent.rollback",
                "action": "ledger_rollback",
                "style": "destructive-action",
                "icon": "edit-undo-symbolic",
            }
        )

    # Zone 2: was die App gesetzt hat — bereits aktiv, kein Rebuild nötig.
    # Ohne diese Zeilen sähe die Startseite „nichts geändert", obwohl gerade
    # Abstände, Flags oder Theme umgestellt wurden.
    for item in live[:4]:
        rows.append(
            {
                "kind": "info",
                "key": f"live-{item.get('name', 'state')}",
                "title": str(item.get("name") or "state"),
                "value": str(item.get("modified") or ""),
                "literal": True,
                "mono": True,
                "icon": "emblem-ok-symbolic",
            }
        )

    return Section("home.recent.title", rows).build(status, _ctx(window, "ledger"))


def _ctx(window, domain):
    from window import PageCtx

    return PageCtx(window, domain)


def _quick(window, status) -> Gtk.Widget:
    theme_status = status.get("theme") or {}
    audio = status.get("audio") or {}
    display = status.get("display") or {}

    dark = str(theme_status.get("mode", "")).lower() == "dark"
    night = display.get("nightLight", display.get("night_light"))
    muted = audio.get("volume_muted", audio.get("volumeMuted"))

    chips = [
        PillChip(tr("common.dark"), icon="weather-clear-night-symbolic", active=dark,
                 on_click=lambda: window.act("theme_toggle")),
        PillChip(tr("devices.nightlight"), icon="weather-clear-symbolic", active=bool(night),
                 on_click=lambda: window.act("display_toggle_nightlight")),
        PillChip(tr("common.mute"), icon="audio-volume-muted-symbolic", active=bool(muted),
                 on_click=lambda: window.act("audio_toggle_mute")),
        PillChip(tr("appearance.wallpaper.label"), icon="preferences-desktop-wallpaper-symbolic",
                 on_click=lambda: window.act("theme_waypaper")),
    ]
    return ChipRow("home.quick.title", chips)


def _areas_grid(window) -> Gtk.Widget:
    import registry

    cards = []
    for cat_id in registry.all_categories():
        if cat_id == "home":
            continue
        meta = registry.CATEGORIES[cat_id]
        cards.append(
            NavCard(
                title=tr(f"nav.{cat_id}"),
                subtitle=tr(f"nav.{cat_id}.sub"),
                icon=meta["icon"],
                on_click=lambda c=cat_id: window.navigate(c),
            )
        )
    return GridSection("home.areas.title", cards, description="home.areas.subtitle")


def _fmt_int(value):
    try:
        return int(round(float(value)))
    except (TypeError, ValueError):
        return value


def build(window, status) -> Gtk.Widget:
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])
    root.append(_hero(status))
    if getattr(window, "view_mode", "live") == "build":
        root.append(_update_card(window, status))
        root.append(_recent(window, status))
        root.append(_areas_grid(window))
    else:
        root.append(_status_grid(window, status))
        root.append(_quick(window, status))
        root.append(_areas_grid(window))
    return root
