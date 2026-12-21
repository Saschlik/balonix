#!/usr/bin/env python3
"""
BalonixOS Nix ↔ GUI Bidirectional Engine.

Reads `settings/modules/<NN-category>/<NN-section>.nix`, extracts `@section` and
`@block` annotations (or auto-infers widgets from Nix expressions and
`system/core/options.nix` when comments are absent), and writes GUI changes back
into the exact `.nix` file with `nix-instantiate --parse` syntax verification.
"""

import fcntl
import os
import re
import shlex
import stat
import subprocess
import tempfile
import time
from .common import BALONIX_DIR, BALONIX_PERSONAL_DIR, SETTINGS_DIR
from .nix_schema import (
    _extract_schema_type_and_desc,
    _find_list_close,
    _find_matching_brace,
    _find_statement_end,
    _is_simple_list_code,
    _is_single_quoted_literal,
    _load_schema as _load_schema_from_file,
    _parse_kv_attrs,
    _parse_options_str,
    _pretty_title,
    _scan_nix_line,
    _schema_entry_from_type,
    _skip_nix_ws_and_comments,
    _summarize_complex_item,
    _unquote_nix_str,
)
from . import state

MODULES_DIR = os.path.join(SETTINGS_DIR, "modules")
OPTIONS_FILE = os.path.join(BALONIX_DIR, "system", "core", "options.nix")

CATEGORY_FOLDERS = {
    "01-appearance": "appearance",
    "02-desktop": "desktop",
    "03-devices": "devices",
    "04-audio": "audio",
    "05-network": "network",
    "06-apps": "apps",
    "07-ai": "ai",
    "08-privacy": "privacy",
    "09-system": "system",
    "10-region": "region",
}
FOLDER_BY_CAT = {v: k for k, v in CATEGORY_FOLDERS.items()}


def _load_schema() -> dict:
    """Extrahiert Options-Metadaten aus `OPTIONS_FILE` exakt nach vollem Optionspfad."""
    return _load_schema_from_file(OPTIONS_FILE)


def _parse_list_body(body_lines: list) -> list:
    items = []
    st = {"in_ml": False, "paren": 0, "brace": 0, "bracket": 0}
    buf: list[str] = []

    for raw in body_lines:
        if buf:
            buf.append(raw)
            _, st = _scan_nix_line(raw, st)
            if not st["in_ml"] and st["paren"] == 0 and st["brace"] == 0 and st["bracket"] == 0:
                items.append({
                    "value": _summarize_complex_item(buf),
                    "enabled": True,
                    "complex": True,
                })
                buf = []
            continue

        s = raw.strip()
        if not s:
            continue

        if s.startswith("#"):
            rest = s[1:].strip()
            if not rest or (" " in rest and not rest.startswith('"')):
                continue
            code_part, _ = _scan_nix_line(rest)
            code = code_part.strip()
            if not code or not _is_simple_list_code(code):
                continue
            items.append({
                "value": _unquote_nix_str(code),
                "enabled": False,
                "complex": False,
            })
            continue

        code_part, st = _scan_nix_line(raw, st)
        if st["in_ml"] or st["paren"] > 0 or st["brace"] > 0 or st["bracket"] > 0:
            buf = [raw]
            continue

        code = code_part.strip()
        if not code:
            continue

        if _is_simple_list_code(code):
            items.append({
                "value": _unquote_nix_str(code),
                "enabled": True,
                "complex": False,
            })
        else:
            items.append({
                "value": _summarize_complex_item([code]),
                "enabled": True,
                "complex": True,
            })

    if buf:
        items.append({
            "value": _summarize_complex_item(buf),
            "enabled": True,
            "complex": True,
        })
    return items


def parse_nix_file(filepath: str, rel_path: str, schema: dict) -> dict:
    with open(filepath, "r", encoding="utf-8") as f:
        lines = f.readlines()

    sec_meta = {
        "title": _pretty_title(os.path.basename(filepath)),
        "icon": "preferences-system-symbolic",
        "desc": f"Deklaratives Nix-Modul ({rel_path})",
        "rel_path": rel_path,
        "blocks": [],
    }

    i = 0
    n = len(lines)
    in_body = False
    pending_comments = []

    while i < n:
        line = lines[i]
        stripped = line.strip()
        if stripped.startswith("# @section"):
            attrs = _parse_kv_attrs(stripped)
            sec_meta["title"] = attrs.get("title", sec_meta["title"])
            sec_meta["icon"] = attrs.get("icon", sec_meta["icon"])
            sec_meta["desc"] = attrs.get("desc", sec_meta["desc"])
            i += 1
            continue

        if not in_body:
            if stripped == "{" or (stripped.endswith("{") and not stripped.startswith("#") and "let" not in stripped and "import" not in stripped and ":" not in stripped):
                in_body = True
            i += 1
            continue

        if stripped.startswith("#"):
            pending_comments.append(stripped)
            i += 1
            continue

        if not stripped or stripped == "}":
            pending_comments = []
            i += 1
            continue

        # Match assignment: attr.path = value; or attr.path = [ ... ];
        m_assign = re.match(r'^([\w.${}\-]+)\s*=\s*(.*)$', stripped)
        if m_assign:
            attr_path = m_assign.group(1)
            rhs = m_assign.group(2).strip()
            block = _build_block(attr_path, rhs, lines, i, pending_comments, rel_path, schema)
            if block:
                if block.get("spec"):
                    sec_meta["blocks"].append(block["spec"])
                i = block["next_i"]
                pending_comments = []
                continue

        pending_comments = []
        i += 1

    return sec_meta


def _rhs_is_list(code_rhs: str) -> bool:
    check = code_rhs.strip()
    for _ in range(2):
        m_pre = re.match(r"^(?:with\s+[\w.]+\s*;|lib\.(?:mkForce|mkDefault))\s*(.*)$", check)
        if m_pre:
            check = m_pre.group(1).strip()
    return check.startswith("[")


def _build_block(attr_path, rhs, lines, idx, comments, rel_path, schema):
    meta = {}
    for c in comments:
        if c.startswith("# @readonly") or c.startswith("# @ignore"):
            return {"next_i": _find_statement_end(lines, idx), "spec": None}
        if c.startswith("# @block"):
            meta.update(_parse_kv_attrs(c))
        elif c.startswith("# @desc"):
            m = re.search(r'@desc(?:="([^"]*)"|\s+(.*))', c)
            if m:
                meta["desc"] = m.group(1) if m.group(1) is not None else m.group(2)
        elif c.startswith("# @icon"):
            m = re.search(r'@icon(?:="([^"]*)"|\s+(\S+))', c)
            if m:
                meta["icon"] = m.group(1) or m.group(2)
        elif c.startswith("# @widget"):
            parts = c[len("# @widget"):].strip().split(None, 1)
            if parts:
                meta["kind"] = parts[0].strip()
                if len(parts) > 1:
                    meta.update(_parse_kv_attrs(parts[1]))

    sch = schema.get(attr_path, {})
    title = meta.get("title") or _pretty_title(attr_path.replace("balonix.", ""))
    desc = meta.get("desc") or sch.get("desc") or ""
    icon = meta.get("icon") or "preferences-other-symbolic"
    kind = meta.get("kind") or sch.get("kind")

    code_rhs, _ = _scan_nix_line(rhs)
    code_rhs_s = code_rhs.strip()

    if _rhs_is_list(code_rhs_s):
        body_lines, next_i = _find_list_close(lines, idx)
        items = _parse_list_body(body_lines)
        readonly = bool(items) and all(it.get("complex") for it in items) and ("kind" not in meta)
        return {
            "next_i": next_i,
            "spec": {
                "attr": attr_path,
                "rel_path": rel_path,
                "title": title,
                "desc": desc,
                "icon": icon,
                "kind": "nix_list",
                "item_kind": meta.get("item_kind", "str"),
                "items": items,
                "readonly": readonly,
            },
        }

    val_raw = code_rhs_s.rstrip(";").strip()
    unwrapped = val_raw
    for prefix in ("lib.mkForce ", "lib.mkDefault "):
        if unwrapped.startswith(prefix):
            unwrapped = unwrapped[len(prefix):].strip()
            break
    if unwrapped in ("true", "false"):
        val = unwrapped == "true"
        kind = kind or "switch"
    elif _is_single_quoted_literal(val_raw):
        val = _unquote_nix_str(val_raw)
        kind = kind or ("select" if sch.get("options") else "entry")
    else:
        try:
            val = int(val_raw) if "." not in val_raw else float(val_raw)
            kind = kind or "slider"
        except ValueError:
            val = val_raw
            kind = kind or "entry"

    options = _parse_options_str(meta["options"]) if "options" in meta else sch.get("options", [])
    spec = {
        "attr": attr_path,
        "rel_path": rel_path,
        "title": title,
        "desc": desc,
        "icon": icon,
        "kind": kind,
        "value": val,
        "options": options,
        "min": float(meta.get("min", 0)),
        "max": float(meta.get("max", max(100, float(val) * 2 if isinstance(val, (int, float)) else 100))),
        "step": float(meta.get("step", 1)),
        "suffix": meta.get("suffix", ""),
    }
    return {"next_i": idx + 1, "spec": spec}


def get_nix_modules_status() -> dict:
    """Scan `settings/modules/` and return structured sections per category."""
    schema = _load_schema()
    out = {cat_id: [] for cat_id in CATEGORY_FOLDERS.values()}
    if not os.path.isdir(MODULES_DIR):
        return out

    for folder in sorted(os.listdir(MODULES_DIR)):
        cat_dir = os.path.join(MODULES_DIR, folder)
        if not os.path.isdir(cat_dir):
            continue
        cat_id = CATEGORY_FOLDERS.get(folder)
        if not cat_id:
            clean = re.sub(r"^\d+[-_]", "", folder)
            cat_id = clean if clean in out else "system"
        for fname in sorted(os.listdir(cat_dir)):
            if not fname.endswith(".nix"):
                continue
            fpath = os.path.join(cat_dir, fname)
            rel_path = os.path.join("modules", folder, fname)
            try:
                sec = parse_nix_file(fpath, rel_path, schema)
                out.setdefault(cat_id, []).append(sec)
            except Exception as exc:
                state.log_error("nix_engine.parse", f"{rel_path}: {exc}")
    return out


def _resolve_safe_module_path(rel_path: str) -> str:
    settings_root = os.path.realpath(SETTINGS_DIR)
    target = os.path.normpath(os.path.join(settings_root, rel_path))
    # Symlinks explizit verbieten (Symlink-Ausbruchsschutz Level 1 / Level 2)
    if os.path.islink(target):
        raise ValueError(f"Symlinks im Einstellungsbaum verboten: {rel_path}")
    real_target = os.path.realpath(target)
    if not real_target.startswith(settings_root + os.sep) or not real_target.endswith(".nix"):
        raise ValueError(f"Ungültiger Modulpfad außerhalb settings: {rel_path}")
    return real_target


def _validate_and_write(fpath: str, new_content: str, action_name: str) -> dict:
    old_content = ""
    if os.path.exists(fpath):
        with open(fpath, "r", encoding="utf-8") as f:
            old_content = f.read()

    # Atomares Schreiben via Tempfile im selben Verzeichnis (verhindert kaputte .nix bei Abbruch)
    dir_name = os.path.dirname(fpath)
    os.makedirs(dir_name, exist_ok=True)
    tmp_fd, tmp_path = tempfile.mkstemp(dir=dir_name, prefix=".tmp_nix_", suffix=".nix")
    try:
        with os.fdopen(tmp_fd, "w", encoding="utf-8") as f:
            f.write(new_content)

        res = subprocess.run(
            ["nix-instantiate", "--parse", tmp_path],
            capture_output=True,
            text=True,
            timeout=5,
        )
        if res.returncode != 0:
            err = (res.stderr or "Syntaxfehler").strip().splitlines()[-1]
            state.log_error(action_name, err)
            return {"ok": False, "error": err}

        # Dateirechte beibehalten (mkstemp erzeugt per Default 0o600)
        mode = os.stat(fpath).st_mode if os.path.exists(fpath) else 0o644
        os.chmod(tmp_path, stat.S_IMODE(mode))

        # Atomar ersetzen
        os.replace(tmp_path, fpath)
    finally:
        if os.path.exists(tmp_path):
            try:
                os.remove(tmp_path)
            except OSError:
                pass

    try:
        os_real = os.path.realpath(BALONIX_DIR)
        state_base = os.path.join(os_real, "state")
        lock_dir = os.path.join(state_base, "rebuild")
        lock_path = os.path.join(lock_dir, "git.lock")
        if os.path.islink(state_base) or os.path.islink(lock_dir) or os.path.islink(lock_path):
            raise ValueError("Unerlaubter Symlink im Rebuild-Lock-Pfad")
        os.makedirs(lock_dir, exist_ok=True)
        with open(lock_path, "a+", encoding="utf-8") as lock_fh:
            deadline = time.monotonic() + 5.0
            acquired = False
            while True:
                try:
                    fcntl.flock(lock_fh.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                    acquired = True
                    break
                except BlockingIOError:
                    if time.monotonic() >= deadline:
                        break
                    time.sleep(0.05)
            if acquired:
                try:
                    subprocess.run(
                        ["git", "-C", os.path.realpath(BALONIX_PERSONAL_DIR), "add", "--intent-to-add", fpath],
                        capture_output=True,
                        timeout=3,
                    )
                finally:
                    fcntl.flock(lock_fh.fileno(), fcntl.LOCK_UN)
    except Exception:
        pass
    try:
        settings_root = os.path.realpath(SETTINGS_DIR)
        real_f = os.path.realpath(fpath)
        rel_name = (
            os.path.relpath(real_f, settings_root)
            if real_f.startswith(settings_root + os.sep)
            else os.path.basename(fpath)
        )
        q_dir = os.path.join(os.path.realpath(BALONIX_DIR), "state", "rebuild")
        os.makedirs(q_dir, exist_ok=True)
        q_file = os.path.join(q_dir, "queue.json")
        q_data = {"items": []}
        if os.path.exists(q_file):
            import json
            with open(q_file, "r", encoding="utf-8") as qf:
                loaded_q = json.load(qf)
                if isinstance(loaded_q, dict) and isinstance(loaded_q.get("items"), list):
                    q_data = loaded_q
        if rel_name not in q_data["items"]:
            q_data["items"].append(rel_name)
        import json
        with open(q_file, "w", encoding="utf-8") as qf:
            json.dump(q_data, qf, indent=2, ensure_ascii=False)
    except Exception:
        pass
    state.push_undo(action_name, fpath, old_content, kind="nix_module")
    return {"ok": True, "path": fpath}


def _format_nix_literal(val, kind_hint: str = "") -> str:
    if isinstance(val, bool) or kind_hint == "switch":
        return "true" if str(val).lower() in ("true", "1", "on", "yes") else "false"
    if kind_hint in ("slider", "spin", "int", "float"):
        try:
            fval = float(val)
            return str(int(fval)) if fval.is_integer() else str(fval)
        except ValueError:
            pass
    s = str(val)
    if kind_hint != "entry" and s in ("true", "false"):
        return s
    escaped = s.replace("\\", "\\\\").replace('"', '\\"')
    return f'"{escaped}"'


def set_nix_value(rel_path: str, attr_path: str, raw_val, kind_hint: str = "") -> dict:
    fpath = _resolve_safe_module_path(rel_path)
    with open(fpath, "r", encoding="utf-8") as f:
        content = f.read()

    lit = _format_nix_literal(raw_val, kind_hint)
    pattern = re.compile(rf"^(\s*{re.escape(attr_path)}\s*=\s*)([^;\n]+)(;\s*(?:#.*)?)$", re.MULTILINE)
    m = pattern.search(content)
    if not m:
        return {"ok": False, "error": f"Attribut {attr_path} nicht in {rel_path} gefunden"}

    existing_rhs = m.group(2).strip()
    wrapper_prefix = ""
    for prefix in ("lib.mkForce ", "lib.mkDefault "):
        if existing_rhs.startswith(prefix):
            wrapper_prefix = prefix
            break
    new_rhs = f"{wrapper_prefix}{lit}"
    new_content = pattern.sub(rf"\g<1>{new_rhs}\g<3>", content, count=1)
    return _validate_and_write(fpath, new_content, f"nix_set:{attr_path}")


def _inspect_list_line(line: str, st: dict) -> tuple[str, str | None, dict]:
    """Klassifiziert eine Zeile innerhalb einer Nix-Liste sicher für Toggle/Remove."""
    was_ml = bool(st["in_ml"] or st["paren"] > 0 or st["brace"] > 0 or st["bracket"] > 0)
    if was_ml:
        _, new_st = _scan_nix_line(line, st)
        return "multiline", None, new_st

    s = line.strip()
    if not s:
        return "empty", None, st
    if s.startswith("]"):
        return "end", None, st

    if s.startswith("#"):
        rest = s[1:].strip()
        if not rest or (" " in rest and not rest.startswith('"')):
            return "comment", None, st
        code_part, _ = _scan_nix_line(rest)
        code = code_part.strip()
        if not code or not _is_simple_list_code(code):
            return "comment", None, st
        return "paused", _unquote_nix_str(code), st

    code_part, new_st = _scan_nix_line(line, st)
    if new_st["in_ml"] or new_st["paren"] > 0 or new_st["brace"] > 0 or new_st["bracket"] > 0:
        return "multiline", None, new_st
    code = code_part.strip()
    if not code:
        return "empty", None, new_st
    if not _is_simple_list_code(code):
        return "complex", None, new_st
    return "active", _unquote_nix_str(code), new_st


def toggle_nix_list_item(rel_path: str, attr_path: str, item_val: str) -> dict:
    fpath = _resolve_safe_module_path(rel_path)
    with open(fpath, "r", encoding="utf-8") as f:
        lines = f.readlines()

    in_list = False
    changed = False
    st = {"in_ml": False, "paren": 0, "brace": 0, "bracket": 0}
    for idx, line in enumerate(lines):
        s = line.strip()
        if not in_list:
            if re.match(rf"^{re.escape(attr_path)}\s*=.*\[", s):
                in_list = True
                if s.endswith("];"):
                    break
            continue
        kind, val, st = _inspect_list_line(line, st)
        if kind == "end":
            break
        if kind in ("active", "paused") and val == item_val:
            indent = re.match(r"^(\s*)", line).group(1)
            if kind == "paused":
                rest = s[1:].strip()
                lines[idx] = f"{indent}{rest}\n"
            else:
                lines[idx] = f"{indent}# {s}\n"
            changed = True
            break

    if not changed:
        return {"ok": False, "error": f"Eintrag {item_val} nicht gefunden"}
    return _validate_and_write(fpath, "".join(lines), f"nix_list_toggle:{attr_path}")


def add_nix_list_item(rel_path: str, attr_path: str, item_val: str, item_kind: str = "str") -> dict:
    item_val = str(item_val).strip()
    if not item_val:
        return {"ok": False, "error": "Leerer Wert"}
    fpath = _resolve_safe_module_path(rel_path)
    with open(fpath, "r", encoding="utf-8") as f:
        lines = f.readlines()

    if item_kind == "port":
        formatted = str(int(item_val))
    elif item_kind == "pkg":
        formatted = item_val
    else:
        escaped = item_val.replace('"', '\\"')
        formatted = f'"{escaped}"'

    in_list = False
    insert_at = -1
    st = {"in_ml": False, "paren": 0, "brace": 0, "bracket": 0}
    for idx, line in enumerate(lines):
        s = line.strip()
        if not in_list:
            if re.match(rf"^{re.escape(attr_path)}\s*=.*\[", s):
                in_list = True
                if s.endswith("];"):
                    lines[idx] = line.replace("];", f"\n    {formatted}\n  ];")
                    return _validate_and_write(fpath, "".join(lines), f"nix_list_add:{attr_path}")
            continue
        was_ml = st["in_ml"] or st["paren"] > 0 or st["brace"] > 0 or st["bracket"] > 0
        if not was_ml and s.startswith("];"):
            insert_at = idx
            break
        _, st = _scan_nix_line(line, st)

    if insert_at == -1:
        return {"ok": False, "error": f"Liste {attr_path} nicht gefunden"}
    lines.insert(insert_at, f"    {formatted}\n")
    return _validate_and_write(fpath, "".join(lines), f"nix_list_add:{attr_path}")


def remove_nix_list_item(rel_path: str, attr_path: str, item_val: str) -> dict:
    fpath = _resolve_safe_module_path(rel_path)
    with open(fpath, "r", encoding="utf-8") as f:
        lines = f.readlines()

    in_list = False
    new_lines = []
    removed = False
    st = {"in_ml": False, "paren": 0, "brace": 0, "bracket": 0}
    for line in lines:
        s = line.strip()
        if not in_list:
            if re.match(rf"^{re.escape(attr_path)}\s*=.*\[", s):
                if not s.endswith("];"):
                    in_list = True
            new_lines.append(line)
            continue
        kind, val, st = _inspect_list_line(line, st)
        if kind == "end":
            in_list = False
            new_lines.append(line)
            continue
        if not removed and kind in ("active", "paused") and val == item_val:
            removed = True
            continue
        new_lines.append(line)

    if not removed:
        return {"ok": False, "error": f"Eintrag {item_val} nicht gefunden"}
    return _validate_and_write(fpath, "".join(new_lines), f"nix_list_remove:{attr_path}")


def add_nix_block(cat_id: str, attr_path: str, raw_val: str, title: str = "", widget_kind: str = "auto") -> dict:
    """GUI → Nix: Erzeugt einen neuen Nix-Codeblock in der passenden Kategorie-Datei."""
    attr_path = attr_path.strip()
    if not attr_path:
        return {"ok": False, "error": "Kein Attributpfad angegeben"}
    if not attr_path.startswith("balonix."):
        attr_path = f"balonix.custom.{attr_path}"

    folder = FOLDER_BY_CAT.get(cat_id, "09-system")
    cat_dir = os.path.join(MODULES_DIR, folder)
    os.makedirs(cat_dir, exist_ok=True)
    nix_files = sorted(f for f in os.listdir(cat_dir) if f.endswith(".nix"))
    target_fname = nix_files[-1] if nix_files else "99-custom.nix"
    fpath = os.path.join(cat_dir, target_fname)

    if not os.path.exists(fpath):
        init_body = (
            f'# @section title="Benutzerdefinierte Module ({cat_id})" icon="preferences-other-symbolic"\n'
            "{ config, pkgs, lib, ... }:\n\n{\n}\n"
        )
        with open(fpath, "w", encoding="utf-8") as f:
            f.write(init_body)

    if widget_kind == "auto":
        if raw_val.lower() in ("true", "false"):
            widget_kind = "switch"
        else:
            try:
                float(raw_val)
                widget_kind = "spin"
            except ValueError:
                widget_kind = "entry"

    lit = _format_nix_literal(raw_val, widget_kind)
    block_title = title.strip() or _pretty_title(attr_path.replace("balonix.", ""))
    block_snippet = (
        f'\n  # @block title="{block_title}"\n'
        f"  # @widget {widget_kind}\n"
        f"  {attr_path} = {lit};\n"
    )

    with open(fpath, "r", encoding="utf-8") as f:
        content = f.read()

    rbrace = content.rfind("}")
    if rbrace == -1:
        return {"ok": False, "error": "Ungültige Nix-Moduldatei"}
    new_content = content[:rbrace] + block_snippet + content[rbrace:]
    return _validate_and_write(fpath, new_content, f"nix_block_add:{attr_path}")
