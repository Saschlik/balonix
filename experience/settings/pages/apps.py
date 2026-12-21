"""Apps & Pakete — App Store (Nix Shelf), Standard-Programme, Onboarding & Flatpak."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, info, select


def _apps(s):
    return s.get("applications") or {}


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    apps = _apps(status)
    ctx = PageCtx(window, "applications")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    store = Section(
        "p.apps.store.title",
        description="p.apps.store.description",
        rows=[
            button("open-store", "p.apps.store.open",
                   label="p.apps.store.open.label",
                   description="p.apps.store.open.description",
                   action="open_nix_shelf",
                   args=("discover",),
                   style="suggested-action",
                   icon="system-software-install-symbolic"),
            button("open-store-installed", "p.apps.store.installed",
                   label="p.apps.store.installed.label",
                   description="p.apps.store.installed.description",
                   action="open_nix_shelf",
                   args=("installed",),
                   icon="package-x-generic-symbolic"),
        ],
    )

    defaults = Section(
        "p.apps.defaults.title",
        description="p.apps.defaults.description",
        rows=[
            select("browser", "p.apps.defaults.browser",
                   options=[(b.get("id"), b.get("name")) for b in (apps.get("availableBrowsers") or [])],
                   value=lambda s: _apps(s).get("defaultBrowser"),
                   action="apps_set_default_browser",
                   icon="web-browser-symbolic"),
            select("files", "p.apps.defaults.files",
                   options=[(f.get("id"), f.get("name")) for f in (apps.get("availableFileManagers") or [])],
                   value=lambda s: _apps(s).get("defaultFileManager"),
                   action="apps_set_default_file_manager",
                   icon="system-file-manager-symbolic"),
            select("editor", "p.apps.defaults.editor",
                   options=[(e.get("id"), e.get("name")) for e in (apps.get("availableEditors") or [])],
                   value=lambda s: _apps(s).get("defaultEditor"),
                   action="apps_set_default_editor",
                   icon="accessories-text-editor-symbolic"),
            info("terminal", "p.apps.defaults.terminal",
                 value=lambda s: str(_apps(s).get("defaultTerminal") or "—"), mono=True,
                 icon="utilities-terminal-symbolic"),
        ],
    )

    onboarding = Section(
        "p.apps.onboarding.title",
        description="p.apps.onboarding.description",
        rows=[
            button("open-onboarding", "p.apps.onboarding.open",
                   label="p.apps.onboarding.open.label",
                   description="p.apps.onboarding.open.description",
                   action="open_onboarding",
                   icon="applications-system-symbolic"),
        ],
    )

    flatpaks = apps.get("installedFlatpaks") or []
    flatpak_rows = [
        info("flatpak", "p.apps.flatpak.available",
             value=lambda s: tr("common.on") if _apps(s).get("flatpakAvailable") else tr("common.off")),
        info("flatpak-count", "p.apps.flatpak.count",
             value=lambda s: str(len(_apps(s).get("installedFlatpaks") or [])), mono=True),
    ]
    if flatpaks:
        for idx, fp in enumerate(flatpaks[:12]):
            if isinstance(fp, dict):
                fp_name = str(fp.get("name") or fp.get("id") or fp.get("app_id") or f"App {idx + 1}")
                fp_id = str(fp.get("id") or fp.get("app_id") or fp.get("version") or "")
            else:
                fp_name = str(fp)
                fp_id = "flatpak"
            flatpak_rows.append(
                info(f"flatpak-app-{idx}", fp_name, value=fp_id, mono=True, literal=True)
            )
    else:
        flatpak_rows.append(info("flatpak-none", "p.apps.flatpak.none", value="—"))

    flatpak = Section(
        "p.apps.flatpak.title",
        description="p.apps.flatpak.description",
        rows=flatpak_rows,
    )

    rebuild = Section(
        "p.apps.rebuild.title",
        description="p.apps.rebuild.description",
        rows=[
            button("rebuild", "p.apps.rebuild.action",
                   label="p.apps.rebuild.action.label",
                   action="apps_nix_rebuild",
                   icon="system-software-install-symbolic",
                   style="suggested-action"),
        ],
    )

    for section in (store, onboarding, rebuild, defaults, flatpak):
        root.append(section.build(status, ctx))
    return root
