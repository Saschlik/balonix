"""Datenschutz & Sicherheit — Firewall, Verschlüsselung, Portale, Secrets."""

import html
import shutil
import subprocess

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, entry, info, select, switch


def _priv(s):
    return s.get("privacy") or {}


def _yes(value) -> str:
    return tr("common.on") if value else tr("common.off")


def _sb_value(s) -> str:
    state = str(_priv(s).get("secureBoot") or "unknown").lower()
    if state == "enabled":
        return tr("p.privacy.security.sb.enabled")
    if state == "setup":
        return tr("p.privacy.security.sb.setup")
    if state == "disabled":
        return tr("p.privacy.security.sb.disabled")
    return tr("common.unknown")


def _apparmor_value(s) -> str:
    priv = _priv(s)
    if priv.get("apparmorActive"):
        return tr("common.on")
    if priv.get("apparmorPendingReboot"):
        return tr("p.privacy.security.apparmor.reboot")
    return tr("common.off")


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    privacy = _priv(status)
    ctx = PageCtx(window, "privacy")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    security = Section(
        "p.privacy.security.title",
        description="p.privacy.security.description",
        rows=[
            info("firewall", "p.privacy.security.firewall",
                 value=lambda s: _yes(_priv(s).get("firewallActive")),
                 icon="security-high-symbolic"),
            info("luks", "p.privacy.security.luks",
                 value=lambda s: _yes(_priv(s).get("luksEncrypted")),
                 icon="drive-harddisk-symbolic"),
            info("tpm2", "p.privacy.security.tpm2",
                 value=lambda s: _yes(_priv(s).get("tpm2Available")),
                 icon="security-high-symbolic"),
            info("secure-boot", "p.privacy.security.secure_boot",
                 value=_sb_value,
                 icon="security-high-symbolic"),
            info("apparmor", "p.privacy.security.apparmor",
                 value=_apparmor_value,
                 icon="security-high-symbolic"),
            info("sandbox", "p.privacy.security.sandbox",
                 value=lambda s: _yes(_priv(s).get("sandboxAvailable")),
                 icon="application-x-executable-symbolic"),
            info("app-sandbox", "p.privacy.security.app_sandbox",
                 value=lambda s: _yes(_priv(s).get("appSandboxAvailable")),
                 icon="security-high-symbolic"),
            info("containers", "p.privacy.security.containers",
                 value=lambda s: _yes(_priv(s).get("podmanAvailable")),
                 icon="application-x-executable-symbolic"),
            info("fido2", "p.privacy.security.fido2",
                 value=lambda s: _yes(_priv(s).get("fido2Available")),
                 icon="dialog-password-symbolic"),
            info("wireguard", "p.privacy.security.wireguard",
                 value=lambda s: _yes(_priv(s).get("wireguardAvailable")),
                 icon="network-vpn-symbolic"),
            info("secrets", "p.privacy.security.secrets",
                 value=lambda s: str(_priv(s).get("agenixSecretsCount") or 0), mono=True,
                 icon="dialog-password-symbolic"),
            button("scan", "p.privacy.security.scan",
                   label="p.privacy.security.scan.label",
                   description="p.privacy.security.scan.description",
                   action="security_secret_scan",
                   icon="system-search-symbolic"),
        ],
    )

    blockout_rows = []
    privacy_apps = privacy.get("privacyApps") or []
    open_windows = privacy.get("openWindows") or []
    installed_apps = privacy.get("installedApps") or []

    open_by_id = {}
    for win in open_windows:
        if isinstance(win, dict) and win.get("app_id"):
            open_by_id[str(win["app_id"]).lower()] = win

    blocked_ids = {
        str(a.get("app_id")).lower()
        for a in privacy_apps
        if isinstance(a, dict) and a.get("app_id") and a.get("blocked", False)
    }

    pick_options = [("__none__", tr("p.privacy.blockout.pick.placeholder"))]
    seen_pick = set(blocked_ids)
    for inst in installed_apps:
        if not isinstance(inst, dict) or not inst.get("app_id"):
            continue
        aid = str(inst["app_id"]).strip()
        norm = aid.lower()
        if not aid or norm in seen_pick:
            continue
        seen_pick.add(norm)
        lbl = str(inst.get("label") or aid).strip()
        pick_options.append((f"{lbl}|{aid}", f"{lbl} ({aid})"))

    if len(pick_options) > 1:
        blockout_rows.append(
            select(
                "blockout-pick",
                "p.privacy.blockout.pick",
                description="p.privacy.blockout.pick.description",
                options=pick_options,
                value=lambda s: "__none__",
                action="privacy_add_app",
                args=lambda s, v: (v,),
            )
        )

    shown_ids = set()
    # 1. Gespeicherte / aktive geschützte Anwendungen
    for app in privacy_apps:
        if not isinstance(app, dict) or not app.get("app_id"):
            continue
        app_id = str(app["app_id"]).strip()
        norm = app_id.lower()
        if not app_id or norm in shown_ids:
            continue
        shown_ids.add(norm)
        app_label = str(app.get("label") or app_id).strip()
        win_info = open_by_id.get(norm)
        if win_info:
            win_title = str(win_info.get("title") or "").strip()
            if win_title and win_title.lower() != app_label.lower():
                desc = f"{tr('p.privacy.blockout.open_now')}: {win_title} · {app_id}"
            else:
                desc = f"{tr('p.privacy.blockout.open_now')} · {app_id}"
        else:
            desc = f"{tr('p.privacy.blockout.saved_rule')} · {app_id}"
        blockout_rows.append(
            switch(
                f"blockout-{app_id}",
                app_label,
                description=desc,
                value=lambda s, aid=app_id: _is_app_blocked(s, aid),
                action="privacy_toggle_app",
                args=lambda s, v, aid=app_id, lbl=app_label: (aid, "true" if v else "false", lbl),
                literal=True,
            )
        )

    # 2. Aktuell geöffnete Niri-Fenster (Live-Erkennung zum sofortigen Schützen per Klick)
    for win in open_windows:
        if not isinstance(win, dict) or not win.get("app_id"):
            continue
        app_id = str(win["app_id"]).strip()
        norm = app_id.lower()
        if not app_id or norm in shown_ids:
            continue
        shown_ids.add(norm)
        app_label = str(win.get("label") or app_id).strip()
        win_title = str(win.get("title") or "").strip()
        if win_title and win_title.lower() != app_label.lower():
            desc = f"{tr('p.privacy.blockout.open_now')}: {win_title} · {app_id}"
        else:
            desc = f"{tr('p.privacy.blockout.open_now')} · {app_id}"
        blockout_rows.append(
            switch(
                f"blockout-{app_id}",
                app_label,
                description=desc,
                value=lambda s, aid=app_id: _is_app_blocked(s, aid),
                action="privacy_toggle_app",
                args=lambda s, v, aid=app_id, lbl=app_label: (aid, "true" if v else "false", lbl),
                literal=True,
            )
        )

    blockout_rows.append(
        entry("blockout-add", "p.privacy.blockout.add",
              placeholder="p.privacy.blockout.add.placeholder",
              description="p.privacy.blockout.add.description",
              action="privacy_add_app",
              label="p.privacy.blockout.add.label",
              icon="list-add-symbolic")
    )
    blockout = Section(
        "p.privacy.blockout.title",
        description="p.privacy.blockout.description",
        rows=blockout_rows,
    )

    portals = Section(
        "p.privacy.portals.title",
        description="p.privacy.portals.description",
        rows=[
            info("camera", "p.privacy.portals.camera",
                 value=lambda s: _yes(_priv(s).get("portalCamera")),
                 icon="camera-web-symbolic"),
            info("microphone", "p.privacy.portals.microphone",
                 value=lambda s: _yes(_priv(s).get("portalMicrophone")),
                 icon="audio-input-microphone-symbolic"),
            info("screencast", "p.privacy.portals.screencast",
                 value=lambda s: _yes(_priv(s).get("portalScreenCast")),
                 icon="video-display-symbolic"),
        ],
    )

    rows = []
    files = _priv(status).get("ageFiles") or []
    for name in files[:6]:
        rows.append(info(f"age-{name}", str(name), value="age", mono=True,
                         icon="text-x-generic-symbolic", literal=True))
    if not rows:
        rows.append(info("age-none", "p.privacy.secrets.none", value="—"))
    rows.append(
        button("clipboard", "p.privacy.clipboard",
               label="p.privacy.clipboard.label",
               description="p.privacy.clipboard.description",
               action="privacy_clear_clipboard",
               icon="edit-clear-symbolic")
    )
    secrets = Section("p.privacy.secrets.title", description="p.privacy.secrets.description", rows=rows)

    assistant = _build_security_assistant(window, status, ctx)
    root.append(security.build(status, ctx))
    root.append(assistant)
    for section in (blockout, portals, secrets):
        root.append(section.build(status, ctx))
    return root


def _launch_terminal(shell_cmd: str, window=None) -> bool:
    """Startet einen geführten Terminal-Assistenten ohne Blockieren der UI."""
    for term, args in (
        ("ghostty", ["-e", "bash", "-lc", shell_cmd]),
        ("foot", ["bash", "-lc", shell_cmd]),
        ("alacritty", ["-e", "bash", "-lc", shell_cmd]),
        ("kitty", ["bash", "-lc", shell_cmd]),
    ):
        if shutil.which(term):
            try:
                subprocess.Popen([term, *args], start_new_session=True)
                return True
            except OSError:
                continue
    if window is not None and hasattr(window, "toast"):
        try:
            window.toast(tr("common.error"))
        except Exception:
            pass
    return False


def _assistant_step_row(title_key: str, desc_key: str, action_key: str,
                        icon_name: str, on_click, *, suggested: bool = False):
    row = Adw.ActionRow()
    row.set_use_markup(False)
    row.set_title(tr(title_key))
    row.set_subtitle(tr(desc_key))
    row.set_title_lines(2)
    row.set_subtitle_lines(2)

    img = Gtk.Image.new_from_icon_name(icon_name)
    img.set_pixel_size(T.LAYOUT["icon"])
    row.add_prefix(img)

    btn = Gtk.Button(label=tr(action_key))
    btn.set_valign(Gtk.Align.CENTER)
    if suggested:
        btn.add_css_class("suggested-action")
    btn.connect("clicked", on_click)
    row.add_suffix(btn)
    row.set_activatable_widget(btn)
    return row, btn


def _build_security_assistant(window, status, ctx) -> Adw.PreferencesGroup:
    """Geführter 3-Schritte-Assistent ohne Katalog-Mutationen (reiner UI-Launcher)."""
    group = Adw.PreferencesGroup()
    group.set_title(html.escape(tr("p.privacy.assistant.title"), quote=False))
    group.set_description(html.escape(tr("p.privacy.assistant.description"), quote=False))

    def _on_luks(_btn):
        cmd = (
            "echo '=== BalonixOS Schritt 1: LUKS2 Volumes ==='; echo; "
            "lsblk -o NAME,PATH,FSTYPE,SIZE,MOUNTPOINT; echo; "
            "read -rp 'Enter zum Schließen...' _"
        )
        _launch_terminal(cmd, window=window)

    def _on_sb(_btn):
        cmd = (
            "echo '=== BalonixOS Schritt 2: Secure Boot (Lanzaboote) ==='; echo; "
            "sudo balonix-setup-secureboot || true; echo; "
            "read -rp 'Enter zum Schließen...' _"
        )
        _launch_terminal(cmd, window=window)

    def _on_tpm2(_btn):
        cmd = (
            "echo '=== BalonixOS Schritt 3: TPM2 Measured Boot (systemd-pcrlock) ==='; echo; "
            "echo 'Erkannte LUKS2-Laufwerke:'; "
            "lsblk -o NAME,PATH,FSTYPE,SIZE | grep -i crypto_LUKS || echo '  (keine LUKS2-Partition erkannt)'; "
            "echo; balonix-enroll-tpm2 --help 2>/dev/null || true; echo; "
            "echo 'Befehl nach Secure-Boot-Aktivierung:'; "
            "echo '  sudo balonix-enroll-tpm2 <LUKS-Geraet> --pcrlock --wipe-tpm2'; echo; "
            "read -rp 'Enter zum Schließen...' _"
        )
        _launch_terminal(cmd, window=window)

    luks_row, _luks_btn = _assistant_step_row(
        "p.privacy.assistant.luks.title",
        "p.privacy.assistant.luks.description",
        "p.privacy.assistant.luks.action",
        "drive-harddisk-symbolic",
        _on_luks,
    )
    sb_row, sb_btn = _assistant_step_row(
        "p.privacy.assistant.sb.title",
        "p.privacy.assistant.sb.description",
        "p.privacy.assistant.sb.action",
        "security-high-symbolic",
        _on_sb,
        suggested=True,
    )
    tpm_row, tpm_btn = _assistant_step_row(
        "p.privacy.assistant.tpm2.title",
        "p.privacy.assistant.tpm2.description",
        "p.privacy.assistant.tpm2.action",
        "security-high-symbolic",
        _on_tpm2,
    )

    def _sync_assistant(cur):
        p = _priv(cur)
        luks_on = bool(p.get("luksEncrypted"))
        luks_state = _yes(luks_on)
        luks_row.set_subtitle(f"{tr('p.privacy.assistant.luks.description')} · {luks_state}")

        sb_state = str(p.get("secureBoot") or "unknown").lower()
        sb_row.set_subtitle(f"{tr('p.privacy.assistant.sb.description')} · {_sb_value(cur)}")
        sb_btn.set_sensitive(sb_state != "enabled")

        tpm_on = bool(p.get("tpm2Available"))
        tpm_row.set_subtitle(f"{tr('p.privacy.assistant.tpm2.description')} · {_yes(tpm_on)}")
        tpm_btn.set_sensitive(tpm_on)

    if ctx is not None and hasattr(ctx, "bind"):
        ctx.bind(_sync_assistant)
    _sync_assistant(status)

    group.add(luks_row)
    group.add(sb_row)
    group.add(tpm_row)
    return group


def _is_app_blocked(status, app_id: str) -> bool:
    target = str(app_id).lower()
    for app in (_priv(status).get("privacyApps") or []):
        if isinstance(app, dict) and str(app.get("app_id") or "").lower() == target:
            return bool(app.get("blocked", False))
    return False
