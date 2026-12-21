"""
BalonixOS Settings 2.0 — Nix ↔ GUI Sektion-Builder.

Übersetzt die modularen `.nix`-Dateien aus `settings/modules/<NN-kategorie>/`
in native Libadwaita-Sektionen und Bedienelemente — und erlaubt das Anlegen
neuer Nix-Blöcke direkt aus der Oberfläche (GUI → Nix).
"""

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Gtk

import backend
from i18n import tr
from widgets import Section, button, entry, expander, info, select, slider, spin, switch


def _block_to_spec(block: dict, sec_idx: int, blk_idx: int) -> dict:
    kind = block.get("kind", "entry")
    rel_path = block["rel_path"]
    attr = block["attr"]
    key_prefix = f"nix-{sec_idx}-{blk_idx}-{attr.replace('.', '-')}"
    title = block.get("title") or attr
    desc = f"{block.get('desc') or ''} · {rel_path} · [{attr}]".strip(" ·")
    icon = block.get("icon") or "preferences-other-symbolic"

    if kind == "switch":
        return switch(
            key_prefix,
            title,
            description=desc,
            value=bool(block.get("value")),
            action="nix_block_set",
            args=lambda _s, v, rp=rel_path, ap=attr: (rp, ap, "true" if v else "false", "switch"),
            icon=icon,
            literal=True,
        )

    if kind == "select":
        opts = [(o[0], o[1]) for o in (block.get("options") or []) if len(o) == 2]
        cur = str(block.get("value") or "")
        if cur and cur not in [o[0] for o in opts]:
            opts.append((cur, cur))
        return select(
            key_prefix,
            title,
            options=opts,
            description=desc,
            value=cur,
            action="nix_block_set",
            args=lambda _s, v, rp=rel_path, ap=attr: (rp, ap, v, "select"),
            icon=icon,
            literal=True,
        )

    if kind == "slider":
        lo = float(block.get("min", 0))
        hi = float(block.get("max", 100))
        val = float(block.get("value") or lo)
        if val < lo:
            lo = val
        if val > hi:
            hi = val
        return slider(
            key_prefix,
            title,
            min=lo,
            max=hi,
            step=float(block.get("step", 1)),
            suffix=str(block.get("suffix") or ""),
            description=desc,
            value=val,
            action="nix_block_set",
            args=lambda _s, v, rp=rel_path, ap=attr: (rp, ap, v, "slider"),
            icon=icon,
            literal=True,
        )

    if kind == "spin":
        lo = float(block.get("min", 0))
        hi = float(block.get("max", 65535))
        val = float(block.get("value") or lo)
        return spin(
            key_prefix,
            title,
            min=lo,
            max=hi,
            step=float(block.get("step", 1)),
            description=desc,
            value=val,
            action="nix_block_set",
            args=lambda _s, v, rp=rel_path, ap=attr: (rp, ap, v, "spin"),
            literal=True,
        )

    if kind == "nix_list":
        item_kind = block.get("item_kind", "str")
        items = block.get("items") or []
        child_rows = []
        for i_idx, item in enumerate(items):
            ival = str(item.get("value") or "")
            if item.get("complex"):
                child_rows.append(
                    info(
                        f"{key_prefix}-complex-{i_idx}",
                        ival,
                        value=tr("p.nix.list.complex_badge"),
                        description=tr("p.nix.list.complex_desc", path=rel_path),
                        icon="accessories-text-editor-symbolic",
                        mono=True,
                        literal=True,
                    )
                )
                continue
            ien = bool(item.get("enabled", True))
            child_rows.append(
                switch(
                    f"{key_prefix}-item-{i_idx}",
                    ival,
                    description=tr("p.nix.list.active") if ien else tr("p.nix.list.paused"),
                    value=ien,
                    action="nix_list_toggle",
                    args=lambda _s, _v, rp=rel_path, ap=attr, iv=ival: (rp, ap, iv),
                    icon="emblem-ok-symbolic" if ien else "media-playback-pause-symbolic",
                    secondary_icon="user-trash-symbolic",
                    secondary_action="nix_list_remove",
                    secondary_args=lambda _s, _v, rp=rel_path, ap=attr, iv=ival: (rp, ap, iv),
                    secondary_tooltip=tr("p.nix.list.remove_title", item=ival),
                    secondary_style="destructive-action",
                    literal=True,
                )
            )
        if not block.get("readonly"):
            child_rows.append(
                entry(
                    f"{key_prefix}-add",
                    tr("p.nix.list.add_title"),
                    description=tr("p.nix.list.add_desc", path=rel_path),
                    placeholder=tr("p.nix.list.add_placeholder"),
                    action="nix_list_add",
                    args=lambda _s, text, rp=rel_path, ap=attr, ik=item_kind: (rp, ap, text, ik),
                    label=tr("p.nix.list.add_label"),
                    icon="list-add-symbolic",
                    literal=True,
                )
            )
        return expander(
            key_prefix,
            f"{title} ({len(items)})",
            description=desc,
            icon=icon,
            rows=child_rows,
            literal=True,
        )

    return entry(
        key_prefix,
        title,
        description=desc,
        value=str(block.get("value") or ""),
        action="nix_block_set",
        args=lambda _s, text, rp=rel_path, ap=attr: (rp, ap, text, "entry"),
        label=tr("p.nix.save"),
        icon=icon,
        literal=True,
    )


def append_for_category(cat_id: str, root_box: Gtk.Widget, window, status: dict) -> None:
    """Hängt alle deklarativen `.nix`-Sektionen einer Kategorie an die Seite an."""
    if cat_id == "home" or not isinstance(root_box, Gtk.Box):
        return

    sections_data = (status.get("nixModules") or {}).get(cat_id) or []
    if not sections_data:
        return

    from window import PageCtx
    ctx = PageCtx(window, cat_id)

    pending = (status.get("rebuild") or {}).get("pending") or []
    cat_rel_paths = {s.get("rel_path") for s in sections_data}
    waiting_here = [p["name"] for p in pending if p.get("name") in cat_rel_paths]

    for s_idx, sec in enumerate(sections_data):
        rows = [
            _block_to_spec(blk, s_idx, b_idx)
            for b_idx, blk in enumerate(sec.get("blocks") or [])
        ]
        rows.append(
            button(
                f"nix-edit-{cat_id}-{s_idx}",
                tr("p.nix.edit_file", path=sec.get("rel_path") or ""),
                description=tr("p.nix.edit_file.desc"),
                label=tr("p.nix.edit_file.label"),
                action="open_config",
                args=(backend.settings_path(sec.get("rel_path") or ""),),
                icon="document-edit-symbolic",
                literal=True,
            )
        )
        if waiting_here and sec.get("rel_path") in waiting_here:
            rows.append(
                button(
                    f"nix-apply-{cat_id}-{s_idx}",
                    tr("p.nix.pending.title"),
                    description=tr("p.nix.pending.desc", path=sec.get("rel_path") or ""),
                    label=tr("p.nix.build_now.label"),
                    action="rebuild_start",
                    style="suggested-action",
                    icon="emblem-synchronizing-symbolic",
                    literal=True,
                )
            )
        if rows:
            section_widget = Section(
                f"NixOS · {sec.get('title')}",
                rows=rows,
                description=sec.get("desc"),
            ).build(status, ctx)
            root_box.append(section_widget)

    target_rel = (sections_data[-1].get("rel_path") if sections_data else None) or f"modules/{cat_id}/99-custom.nix"
    ide_section = Section(
        tr("p.nix.ide.title"),
        description=tr("p.nix.ide.desc"),
        rows=[
            button(
                f"nix-open-ide-{cat_id}",
                tr("p.nix.ide.row_title"),
                description=tr("p.nix.ide.row_desc", path=target_rel),
                label=tr("p.nix.ide.label"),
                action="open_config",
                args=(backend.settings_path(target_rel),),
                style="suggested-action",
                icon="accessories-text-editor-symbolic",
                literal=True,
            )
        ],
    ).build(status, ctx)
    root_box.append(ide_section)


def build_for_category(cat_id: str, window, status: dict) -> Gtk.Widget:
    """Baut eine reine Build-Seite (nur deklarative NixOS-Module) für `cat_id`."""
    import tokens as T
    from window import PageCtx

    ctx = PageCtx(window, cat_id)
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=T.SPACE["xxl"])

    reb = (status or {}).get("rebuild") or {}
    pending = reb.get("pending") or []
    pending_names = ", ".join(str(p.get("name", "?")) for p in pending) if pending else tr("p.nix.bar.none")
    build_bar = Section(
        tr("p.nix.bar.title"),
        description=tr("p.nix.bar.desc"),
        rows=[
            info("nix-pending-files", tr("p.nix.bar.pending"), value=pending_names, mono=True, literal=True),
            button(
                f"nix-build-now-{cat_id}",
                tr("p.nix.bar.build"),
                description=tr("p.nix.bar.build_desc"),
                label=tr("p.nix.build_now.label"),
                action="rebuild_start",
                style="suggested-action",
                icon="system-software-install-symbolic",
                literal=True,
            ),
        ],
    ).build(status, ctx)
    root.append(build_bar)

    append_for_category(cat_id, root, window, status)
    return root

