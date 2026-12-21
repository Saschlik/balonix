"""System & Updates — Über, Updates, Generationen, Hardware, Speicher, Sitzung."""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import backend
import tokens as T
from i18n import tr
from widgets import Section, button, info, switch


def _nixos(s):
    return s.get("nixos") or {}


def _hw(s):
    return s.get("hardware") or {}


def _ident(s):
    return s.get("osIdentity") or {}


def _num(v, suffix="", digits=0):
    if v is None or v == "":
        return "—"
    try:
        n = float(v)
        return f"{n:.{digits}f}{suffix}" if digits else f"{int(round(n))}{suffix}"
    except (TypeError, ValueError):
        return f"{v}{suffix}"


def build(window, status) -> Gtk.Widget:
    from window import PageCtx

    ctx = PageCtx(window, "nixos")
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    about = Section(
        "p.system.about.title",
        rows=[
            info("os", "p.system.about.os", value=lambda s: str(_ident(s).get("os_name") or "BalonixOS")),
            info("app-version", "p.system.about.app_version", value=T.APP_VERSION, mono=True),
            info("kernel", "p.system.about.kernel", value=lambda s: str(_ident(s).get("kernel") or "—"), mono=True),
            info("host", "p.system.about.host", value=lambda s: str(_ident(s).get("hostname") or "—"), mono=True),
            info("compositor", "p.system.about.compositor", value=lambda s: str(_ident(s).get("compositor") or "—")),
            info("generation", "p.system.about.generation",
                 value=lambda s: str(_nixos(s).get("generation") or "—"), mono=True),
            info("os-repo", "p.system.about.os_repo",
                 value=lambda s: str(_ident(s).get("osRepoPath") or backend.REPO_DIR), mono=True),
            info("personal-repo", "p.system.about.personal_repo",
                 value=lambda s: str(_ident(s).get("personalRepoPath") or backend.PERSONAL_REPO_DIR), mono=True),
        ],
    )

    updates = Section(
        "p.system.updates.title",
        description="p.system.updates.description",
        rows=[
            info("total-gens", "p.system.updates.generations",
                 value=lambda s: str(_nixos(s).get("total_generations") or 0), mono=True),
            button("check", "p.system.updates.check",
                   label="p.system.updates.check.label",
                   action="internal:update_check",
                   icon="software-update-available-symbolic"),
            button("update-os", "p.system.updates.os_update",
                   label="p.system.updates.os_update.label",
                   description="p.system.updates.os_update.description",
                   action="system_update_os",
                   icon="system-software-update-symbolic",
                   style="suggested-action",
                   enabled=lambda s: (_reb(s).get("state") or {}).get("state") != "running"),
            button("gc", "p.system.updates.gc",
                   label="p.system.updates.gc.label",
                   description="p.system.updates.gc.description",
                   action="nix_gc",
                   icon="user-trash-symbolic"),
            button("old-gens", "p.system.updates.old",
                   label="p.system.updates.old.label",
                   description="p.system.updates.old.description",
                   action="delete_old_generations",
                   style="destructive-action",
                   icon="edit-delete-symbolic"),
        ],
    )

    # ── Übernehmen (Takt `generation`, ADR-0012) ──────────────────────────
    # Deklarative Änderungen wirken erst nach Build und Wechsel. Diese Sektion
    # sagt, was wartet, und löst über Polkit genau einen Vorgang aus.
    def _reb(s):
        return s.get("rebuild") or {}

    def _apply_state(s):
        info = _reb(s)
        state = (info.get("state") or {}).get("state")
        if state == "running":
            return tr("p.system.apply.running")
        if state == "unavailable":
            return tr("p.system.apply.unavailable")
        if state == "failed":
            return tr("p.system.apply.failed_last")
        last = info.get("last") or {}
        if last and not last.get("ok"):
            return last.get("message") or tr("p.system.apply.failed_last")
        return tr("p.system.apply.idle")

    def _pending_text(s):
        pending = _reb(s).get("pending") or []
        if not pending:
            return tr("p.system.apply.pending.none")
        return ", ".join(str(p.get("name", "?")) for p in pending)

    def _applied_text(s):
        applied = _reb(s).get("applied") or {}
        generation = str(applied.get("generation") or "").rstrip("/").split("/")[-1]
        stamp = str(applied.get("at") or "")
        if not generation and not stamp:
            cur_gen = _nixos(s).get("current_generation")
            if cur_gen is not None:
                return tr("home.generation", n=cur_gen)
            gen_str = str(_nixos(s).get("generation") or "").strip()
            if gen_str:
                return gen_str
            return tr("p.system.apply.never")
        return f"{generation or '—'} · {stamp}" if stamp else generation

    pending_items = _reb(status).get("pending") or []
    apply_rows = [
        info("apply-applied", "p.system.apply.generation", value=_applied_text, mono=True),
        info("apply-state", "p.system.apply.state", value=_apply_state),
    ]
    if pending_items:
        for idx, item in enumerate(pending_items):
            rel_name = str(item.get("name") or "?")
            full_path = str(item.get("path") or "")
            file_title = rel_name.rsplit("/", 1)[-1]
            if full_path:
                apply_rows.append(
                    button(
                        f"apply-pending-{idx}",
                        file_title,
                        label="p.system.maintenance.open.label",
                        description=rel_name,
                        action="open_config",
                        args=(full_path,),
                        icon="text-x-generic-symbolic",
                        literal=True,
                    )
                )
            else:
                apply_rows.append(
                    info(
                        f"apply-pending-{idx}",
                        file_title,
                        value=rel_name,
                        icon="text-x-generic-symbolic",
                        literal=True,
                    )
                )
    else:
        apply_rows.append(
            info("apply-pending", "p.system.apply.pending", value=_pending_text)
        )

    apply_rows.extend(
        [
            button("apply-start", "p.system.apply.start",
                   label="p.system.apply.start.label",
                   description="p.system.apply.start.description",
                   action="rebuild_start",
                   icon="software-update-available-symbolic",
                   style="suggested-action",
                   # Während eines Laufs nicht noch einmal auslösen.
                   enabled=lambda s: (_reb(s).get("state") or {}).get("state") != "running"),
            button("apply-rollback", "p.system.apply.rollback",
                   label="p.system.apply.rollback.label",
                   description="p.system.apply.rollback.description",
                   action="rollback_start",
                   icon="edit-undo-symbolic",
                   style="destructive-action",
                   enabled=lambda s: (_reb(s).get("state") or {}).get("state") != "running"),
        ]
    )

    apply_section = Section(
        "p.system.apply.title",
        description="p.system.apply.description",
        rows=apply_rows,
    )

    gen_rows = []
    for gen in (_nixos(status).get("generations") or [])[:5]:
        number = gen.get("number")
        stamp = f"{gen.get('date', '—')} · {gen.get('kernel', '')}".strip()
        if gen.get("current"):
            gen_rows.append(
                info(f"gen-{number}", tr("home.generation", n=number),
                     value=stamp,
                     description="p.system.generations.current",
                     mono=True)
            )
        else:
            # Eine Zeile pro System-Stand: Titel + Datum + Zurückrollen rechts.
            gen_rows.append(
                button(f"gen-{number}", tr("home.generation", n=number),
                       label="p.system.generations.rollback.label",
                       description=stamp,
                       action="rollback_generation",
                       args=(number,),
                       style="destructive-action",
                       literal=True)
            )
    generations = Section("p.system.generations.title",
                          description="p.system.generations.description", rows=gen_rows)

    def _cpu_summary(s):
        hw = _hw(s)
        util = _num(hw.get("cpu_util_pct"), " %", dash="")
        if not util and hw.get("cpuLoad") not in (None, ""):
            util = f"Load {hw.get('cpuLoad')}"
        return f"{util or '—'} · {_num(hw.get('cpu_temp_c'), ' °C')}"

    hardware = Section(
        "p.system.hardware.title",
        rows=[
            info("cpu", "p.system.hardware.cpu",
                 value=_cpu_summary,
                 mono=True),
            info("gpu", "p.system.hardware.gpu",
                 value=lambda s: f"{_hw(s).get('gpuName') or 'GPU'} · {_hw(s).get('gpuTemp', '—')} · {_hw(s).get('gpuPower', '—')}",
                 description=str(_hw(status).get("gpuMemory") or _hw(status).get("gpuDriver") or ""),
                 mono=True),
            info("ram", "p.system.hardware.ram",
                 value=lambda s: str(_hw(s).get("ramUsage") or "—"), mono=True),
            info("uptime", "p.system.hardware.uptime",
                 value=lambda s: str(_hw(s).get("uptime") or "—"), mono=True),
        ],
    )

    mount_rows = []
    for mount in ((status.get("storage") or {}).get("mounts") or [])[:4]:
        point = str(mount.get("mountpoint") or "—")
        mount_rows.append(
            info(f"mount-{point}", point,
                 value=f"{mount.get('avail', '—')} / {mount.get('size', '—')}",
                 description=tr("p.system.storage.used",
                                fstype=mount.get("fstype", ""),
                                used=mount.get("used", "")),
                 mono=True,
                 icon="drive-harddisk-symbolic",
                 literal=True)
        )
    storage = Section("p.system.storage.title", rows=mount_rows)

    session = Section(
        "p.system.session.title",
        description="p.system.session.description",
        rows=[
            switch("restore", "p.system.session.restore",
                   value=lambda s: bool((s.get("sessionRestore") or {}).get("enabled")),
                   action="session_restore_toggle",
                   args=lambda s, v: ("true" if v else "false",),
                   icon="document-revert-symbolic"),
            button("restore-test", "p.system.session.test",
                   label="p.system.session.test.label",
                   description="p.system.session.test.description",
                   action="test_session_restore",
                   icon="window-new-symbolic"),
        ],
    )

    # ── Wartung: was die alte App unter „Erweitert“ hatte ───────────────────
    maintenance = Section(
        "p.system.maintenance.title",
        description="p.system.maintenance.description",
        rows=[
            button("shell-reload", "p.system.maintenance.shell",
                   label="p.system.maintenance.shell.label",
                   description="p.system.maintenance.shell.description",
                   action="shell_reload",
                   icon="view-refresh-symbolic"),
            button("open-notes", "p.system.maintenance.notes",
                   label="p.system.maintenance.notes.label",
                   action="open_balonix_space",
                   args=("notes",),
                   icon="x-office-document-symbolic"),
            button("edit-terminal", "p.system.maintenance.terminal",
                   label="p.system.maintenance.open.label",
                   description="p.system.maintenance.terminal.description",
                   action="open_config",
                   args=("~/balonixOS/settings/overrides/ghostty.conf",),
                   icon="utilities-terminal-symbolic"),
        ],
    )

    view_mode = getattr(window, "view_mode", "live")
    if view_mode == "build":
        active_sections = (apply_section, updates, generations)
    else:
        active_sections = (about, hardware, storage, session, maintenance)

    for section in active_sections:
        root.append(section.build(status, ctx))
    return root
