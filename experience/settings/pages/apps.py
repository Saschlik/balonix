"""Apps & Pakete — Standard-Programme, Nix-Suche/Installation, Onboarding & Flatpak."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import tokens as T
from i18n import tr
from widgets import Section, button, entry, info, select


def _apps(s):
    return s.get("applications") or {}


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    apps = _apps(status)
    ctx = PageCtx(window, "applications")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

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
                   style="suggested-action",
                   icon="applications-system-symbolic"),
        ],
    )

    search = Section(
        "p.apps.nix.title",
        description="p.apps.nix.description",
        rows=[
            entry("nix-search", "p.apps.nix.search",
                  placeholder="p.apps.nix.search.placeholder",
                  action="apps_nix_search",
                  label="p.apps.nix.search.label",
                  icon="system-search-symbolic"),
        ],
    )

    results_section = None
    found = (apps.get("nixSearch") or {})
    results = found.get("results") or []
    if results:
        rows = []
        query = str(found.get("query") or "")
        for item in results[:6]:
            attr = str(item.get("attr") or item.get("pname") or "")
            installed = bool(item.get("isInstalled"))
            version = str(item.get("version") or "").strip() or None
            desc = str(item.get("description") or "").strip()[:90] or None
            rows.append(
                button(
                    f"nix-{attr}",
                    attr,
                    label="p.apps.nix.remove.label" if installed else "p.apps.nix.install.label",
                    description=desc,
                    badge=version,
                    action="apps_nix_uninstall" if installed else "apps_nix_install",
                    args=(attr,),
                    style="destructive-action" if installed else "suggested-action",
                    icon="emblem-ok-symbolic" if installed else "package-x-generic-symbolic",
                    literal=True,
                )
            )
        results_section = Section("p.apps.nix.results", description="p.apps.nix.results.description", rows=rows)
    elif str(found.get("query") or "").strip():
        results_section = Section(
            "p.apps.nix.results",
            rows=[info("nix-empty", "p.apps.nix.empty", value=str(found.get("query") or ""), mono=True)],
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

    active_sections = [search]
    if results_section is not None:
        active_sections.append(results_section)
    active_sections.extend([onboarding, rebuild, defaults, flatpak])

    for section in active_sections:
        root.append(section.build(status, ctx))
    return root
