#!/usr/bin/env python3
"""Pure Nix lexer, statement scanner, list splitter, and `options.nix` schema loader."""

import os
import re

from .common import BALONIX_DIR

DEFAULT_OPTIONS_FILE = os.path.join(BALONIX_DIR, "system", "core", "options.nix")


def _parse_kv_attrs(line: str) -> dict:
    """Parse key="value" or key=value pairs from a directive line."""
    out = {}
    for m in re.finditer(r'(\w+)=(?:"([^"]*)"|(\S+))', line):
        k = m.group(1)
        v = m.group(2) if m.group(2) is not None else m.group(3)
        out[k] = v
    return out


def _pretty_title(raw: str) -> str:
    clean = re.sub(r"^\d+[-_]", "", raw)
    clean = re.sub(r"\.nix$", "", clean)
    clean = clean.replace("-", " ").replace("_", " ").replace(".", " · ")
    return clean.strip().title() or raw


def _parse_options_str(opt_str: str) -> list:
    out = []
    for part in (opt_str or "").split(","):
        part = part.strip()
        if not part:
            continue
        if ":" in part:
            k, v = part.split(":", 1)
            out.append([k.strip(), v.strip()])
        else:
            out.append([part, part])
    return out


def _scan_nix_line(line: str, state: dict | None = None) -> tuple[str, dict]:
    """Scannt eine Nix-Zeile unter Beachtung von Strings, `''...''` und `#`-Kommentaren."""
    st = dict(state or {"in_ml": False, "paren": 0, "brace": 0, "bracket": 0})
    in_ml = bool(st.get("in_ml", False))
    paren = int(st.get("paren", 0))
    brace = int(st.get("brace", 0))
    bracket = int(st.get("bracket", 0))

    code_chars: list[str] = []
    i = 0
    n = len(line)
    while i < n:
        ch = line[i]
        if in_ml:
            if line[i : i + 2] == "''":
                nxt = line[i + 2 : i + 3]
                if nxt == "'":
                    code_chars.append("'''")
                    i += 3
                    continue
                if nxt == "\\":
                    end_esc = min(n, i + 3)
                    code_chars.append(line[i:end_esc])
                    i = end_esc
                    continue
                if nxt == "$":
                    code_chars.append("''$")
                    i += 2
                    continue
                in_ml = False
                code_chars.append("''")
                i += 2
                continue
            code_chars.append(ch)
            i += 1
            continue

        if line[i : i + 2] == "''":
            in_ml = True
            code_chars.append("''")
            i += 2
            continue

        if ch == '"':
            code_chars.append(ch)
            i += 1
            while i < n:
                c = line[i]
                code_chars.append(c)
                if c == "\\" and i + 1 < n:
                    code_chars.append(line[i + 1])
                    i += 2
                    continue
                i += 1
                if c == '"':
                    break
            continue

        if ch == "#":
            break

        if ch == "(":
            paren += 1
        elif ch == ")":
            paren = max(0, paren - 1)
        elif ch == "{":
            brace += 1
        elif ch == "}":
            brace = max(0, brace - 1)
        elif ch == "[":
            bracket += 1
        elif ch == "]":
            bracket = max(0, bracket - 1)

        code_chars.append(ch)
        i += 1

    return "".join(code_chars), {
        "in_ml": in_ml,
        "paren": paren,
        "brace": brace,
        "bracket": bracket,
    }


def _is_single_quoted_literal(code: str) -> bool:
    if len(code) < 2 or not (code.startswith('"') and code.endswith('"')):
        return False
    i = 1
    n = len(code)
    while i < n:
        c = code[i]
        if c == "\\" and i + 1 < n:
            i += 2
            continue
        if c == '"':
            return i == n - 1
        i += 1
    return False


def _is_simple_list_code(code: str) -> bool:
    if not code:
        return False
    if _is_single_quoted_literal(code):
        return True
    if any(ch.isspace() for ch in code):
        return False
    if code.startswith(("(", "{", "[", "''")) or "''" in code:
        return False
    return True


def _unquote_nix_str(code: str) -> str:
    if _is_single_quoted_literal(code):
        return code[1:-1].replace('\\"', '"').replace("\\\\", "\\")
    return code


def _summarize_complex_item(raw_lines: list[str]) -> str:
    joined = "".join(raw_lines) if any(ln.endswith("\n") for ln in raw_lines) else "\n".join(raw_lines)
    collapsed = re.sub(r"''.*?''", "…", joined, flags=re.DOTALL)
    summary = re.sub(r"\s+", " ", collapsed).strip()
    if len(summary) > 96:
        return summary[:95].rstrip() + "…"
    return summary


def _find_statement_end(lines: list[str], start_idx: int) -> int:
    in_ml = False
    paren = 0
    brace = 0
    bracket = 0
    for j in range(start_idx, len(lines)):
        line = lines[j]
        i = 0
        n = len(line)
        while i < n:
            ch = line[i]
            if in_ml:
                if line[i : i + 2] == "''":
                    nxt = line[i + 2 : i + 3]
                    if nxt == "'":
                        i += 3
                        continue
                    if nxt == "\\":
                        i = min(n, i + 3)
                        continue
                    if nxt == "$":
                        i += 2
                        continue
                    in_ml = False
                    i += 2
                    continue
                i += 1
                continue
            if line[i : i + 2] == "''":
                in_ml = True
                i += 2
                continue
            if ch == '"':
                i += 1
                while i < n:
                    c = line[i]
                    if c == "\\" and i + 1 < n:
                        i += 2
                        continue
                    i += 1
                    if c == '"':
                        break
                continue
            if ch == "#":
                break
            if ch == "(":
                paren += 1
            elif ch == ")":
                paren = max(0, paren - 1)
            elif ch == "{":
                brace += 1
            elif ch == "}":
                brace = max(0, brace - 1)
            elif ch == "[":
                bracket += 1
            elif ch == "]":
                bracket = max(0, bracket - 1)
            elif ch == ";" and paren == 0 and brace == 0 and bracket == 0:
                return j + 1
            i += 1
    return len(lines)


def _find_list_close(lines: list[str], start_idx: int) -> tuple[list[str], int]:
    """Findet die schließende `]` der Liste ab `start_idx` und gibt `(body_lines, next_i)` zurück."""
    in_ml = False
    paren = 0
    brace = 0
    bracket = 0
    opened = False
    body_lines: list[str] = []

    line0 = lines[start_idx]
    eq_pos = line0.find("=")
    start_col = eq_pos + 1 if eq_pos != -1 else 0

    for j in range(start_idx, len(lines)):
        line = lines[j]
        i = start_col if j == start_idx else 0
        n = len(line)
        open_end_col = i
        while i < n:
            ch = line[i]
            if in_ml:
                if line[i : i + 2] == "''":
                    nxt = line[i + 2 : i + 3]
                    if nxt == "'":
                        i += 3
                        continue
                    if nxt == "\\":
                        i = min(n, i + 3)
                        continue
                    if nxt == "$":
                        i += 2
                        continue
                    in_ml = False
                    i += 2
                    continue
                i += 1
                continue
            if line[i : i + 2] == "''":
                in_ml = True
                i += 2
                continue
            if ch == '"':
                i += 1
                while i < n:
                    c = line[i]
                    if c == "\\" and i + 1 < n:
                        i += 2
                        continue
                    i += 1
                    if c == '"':
                        break
                continue
            if ch == "#":
                break
            if ch == "(":
                paren += 1
            elif ch == ")":
                paren = max(0, paren - 1)
            elif ch == "{":
                brace += 1
            elif ch == "}":
                brace = max(0, brace - 1)
            elif ch == "[":
                bracket += 1
                if not opened and paren == 0 and brace == 0 and bracket == 1:
                    opened = True
                    open_end_col = i + 1
            elif ch == "]":
                bracket = max(0, bracket - 1)
                if opened and paren == 0 and brace == 0 and bracket == 0:
                    if j == start_idx:
                        seg = line[open_end_col:i]
                        if seg.strip():
                            body_lines.append(seg)
                    else:
                        prefix = line[:i]
                        if prefix.strip():
                            body_lines.append(prefix)
                    next_i = _find_statement_end(lines, j)
                    return body_lines, next_i
            i += 1

        if opened:
            if j == start_idx:
                tail = line[open_end_col:]
                if tail.strip():
                    body_lines.append(tail)
            else:
                body_lines.append(line)

    return body_lines, len(lines)


def _extract_schema_type_and_desc(body: str) -> tuple[str, str]:
    """Extrahiert `type = ...;` und `description = ...;` string-sicher aus einem mkOption-Block."""
    t_expr = ""
    desc = ""

    # Strip comments and tokenize key = value; at depth 0 of mkOption body
    i = 0
    n = len(body)
    while i < n:
        ch = body[i]
        if ch.isspace():
            i += 1
            continue
        if ch == "#":
            nl = body.find("\n", i)
            i = n if nl == -1 else nl + 1
            continue
        m_key = re.match(r"([\w.]+)\s*=", body[i:])
        if not m_key:
            i += 1
            continue
        key = m_key.group(1)
        val_start = i + m_key.end()
        # Scan until ';' at depth 0 outside strings/comments
        j = val_start
        in_ml = False
        paren = 0
        brace = 0
        bracket = 0
        while j < n:
            c = body[j]
            if in_ml:
                if body[j : j + 2] == "''":
                    nxt = body[j + 2 : j + 3]
                    if nxt == "'":
                        j += 3
                        continue
                    if nxt == "\\":
                        j = min(n, j + 3)
                        continue
                    if nxt == "$":
                        j += 2
                        continue
                    in_ml = False
                    j += 2
                    continue
                j += 1
                continue
            if body[j : j + 2] == "''":
                in_ml = True
                j += 2
                continue
            if c == '"':
                j += 1
                while j < n:
                    sc = body[j]
                    if sc == "\\" and j + 1 < n:
                        j += 2
                        continue
                    j += 1
                    if sc == '"':
                        break
                continue
            if c == "#":
                nl = body.find("\n", j)
                j = n if nl == -1 else nl + 1
                continue
            if c == "(":
                paren += 1
            elif c == ")":
                paren = max(0, paren - 1)
            elif c == "{":
                brace += 1
            elif c == "}":
                brace = max(0, brace - 1)
            elif c == "[":
                bracket += 1
            elif c == "]":
                bracket = max(0, bracket - 1)
            elif c == ";" and paren == 0 and brace == 0 and bracket == 0:
                break
            j += 1

        val_raw = body[val_start:j].strip()
        if key == "type":
            t_expr = val_raw
        elif key == "description":
            if val_raw.startswith('"') and val_raw.endswith('"') and len(val_raw) >= 2:
                desc = _unquote_nix_str(val_raw)
            elif val_raw.startswith("''") and val_raw.endswith("''") and len(val_raw) >= 4:
                inner = val_raw[2:-2].strip("\n")
                desc = " ".join(ln.strip() for ln in inner.splitlines() if ln.strip())
        i = j + 1

    return t_expr, desc


def _schema_entry_from_type(t_expr: str, desc: str) -> dict:
    entry: dict = {"type": t_expr}
    enum_m = re.search(r"enum\s*\[\s*([^\]]+)\]", t_expr)
    if enum_m:
        vals = re.findall(r'"([^"]+)"', enum_m.group(1))
        entry["kind"] = "select"
        entry["options"] = [[v, v] for v in vals]
    elif re.search(r"\bbool\b", t_expr):
        entry["kind"] = "switch"
    elif "listOf" in t_expr:
        entry["kind"] = "nix_list"
    elif re.search(r"\b(?:ints?|ports?)\b", t_expr):
        entry["kind"] = "spin"
    else:
        entry["kind"] = "entry"
    if desc:
        entry["desc"] = desc
    return entry


def _skip_nix_ws_and_comments(src: str, i: int) -> int:
    n = len(src)
    while i < n:
        if src[i].isspace():
            i += 1
        elif src[i] == "#":
            nl = src.find("\n", i)
            i = n if nl == -1 else nl + 1
        else:
            break
    return i


def _find_matching_brace(src: str, open_idx: int) -> int:
    """Findet das zu `src[open_idx] == '{'` passende `}` unter Beachtung von Strings und Kommentaren."""
    n = len(src)
    i = open_idx + 1
    depth = 1
    in_ml = False
    while i < n:
        c = src[i]
        if in_ml:
            if src[i : i + 2] == "''":
                nxt = src[i + 2 : i + 3]
                if nxt == "'":
                    i += 3
                    continue
                if nxt == "\\":
                    i = min(n, i + 3)
                    continue
                if nxt == "$":
                    i += 2
                    continue
                in_ml = False
                i += 2
                continue
            i += 1
            continue
        if src[i : i + 2] == "''":
            in_ml = True
            i += 2
            continue
        if c == '"':
            i += 1
            while i < n:
                sc = src[i]
                if sc == "\\" and i + 1 < n:
                    i += 2
                    continue
                i += 1
                if sc == '"':
                    break
            continue
        if c == "#":
            nl = src.find("\n", i)
            i = n if nl == -1 else nl + 1
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n - 1


def _load_schema(options_file: str = DEFAULT_OPTIONS_FILE) -> dict:
    """Extrahiert Options-Metadaten aus system/core/options.nix exakt nach vollem Optionspfad."""
    schema: dict = {}
    if not os.path.exists(options_file):
        return schema
    try:
        with open(options_file, "r", encoding="utf-8") as f:
            src = f.read()

        n = len(src)
        i = _skip_nix_ws_and_comments(src, 0)
        # Skip function header `{ ... }:`
        if i < n and src[i] == "{":
            close_hdr = _find_matching_brace(src, i)
            after_hdr = _skip_nix_ws_and_comments(src, close_hdr + 1)
            if after_hdr < n and src[after_hdr] == ":":
                i = _skip_nix_ws_and_comments(src, after_hdr + 1)
        # Skip `let ... in`
        if src[i : i + 3] == "let" and (i + 3 >= n or src[i + 3].isspace()):
            i += 3
            while i < n:
                i = _skip_nix_ws_and_comments(src, i)
                if i >= n:
                    break
                if src[i : i + 2] == "in" and (i + 2 >= n or src[i + 2].isspace() or src[i + 2] == "{"):
                    i = _skip_nix_ws_and_comments(src, i + 2)
                    break
                if src[i] == "{":
                    i = _find_matching_brace(src, i) + 1
                elif src[i] == '"':
                    i += 1
                    while i < n:
                        if src[i] == "\\" and i + 1 < n:
                            i += 2
                            continue
                        i += 1
                        if src[i - 1] == '"':
                            break
                else:
                    i += 1

        if i >= n or src[i] != "{":
            return schema

        path_stack: list[str] = []
        frame_sizes: list[int] = [0]
        i += 1

        while i < n and frame_sizes:
            i = _skip_nix_ws_and_comments(src, i)
            if i >= n:
                break
            if src[i] == "}":
                pop_cnt = frame_sizes.pop()
                if pop_cnt:
                    del path_stack[-pop_cnt:]
                i = _skip_nix_ws_and_comments(src, i + 1)
                if i < n and src[i] == ";":
                    i += 1
                continue

            m_assign = re.match(r"([\w.-]+)\s*=", src[i:])
            if not m_assign:
                i += 1
                continue

            lhs = m_assign.group(1)
            lhs_parts = lhs.split(".")
            j = _skip_nix_ws_and_comments(src, i + m_assign.end())

            # mkOption { ... } or lib.mkOption { ... }
            m_mkopt = re.match(r"(?:lib\.)?mkOption\b", src[j:])
            if m_mkopt:
                brace_pos = _skip_nix_ws_and_comments(src, j + m_mkopt.end())
                if brace_pos < n and src[brace_pos] == "{":
                    close_pos = _find_matching_brace(src, brace_pos)
                    body = src[brace_pos + 1 : close_pos]
                    t_expr, desc = _extract_schema_type_and_desc(body)
                    full_path = ".".join(path_stack + lhs_parts)
                    if full_path.startswith("options."):
                        full_path = full_path[len("options.") :]
                    schema[full_path] = _schema_entry_from_type(t_expr, desc)
                    semi = _skip_nix_ws_and_comments(src, close_pos + 1)
                    i = semi + 1 if semi < n and src[semi] == ";" else close_pos + 1
                    continue

            # lib.mkEnableOption "..."
            m_mken = re.match(r"(?:lib\.)?mkEnableOption\b", src[j:])
            if m_mken:
                str_pos = _skip_nix_ws_and_comments(src, j + m_mken.end())
                desc = ""
                end_pos = str_pos
                if str_pos < n and src[str_pos] == '"':
                    k = str_pos + 1
                    while k < n:
                        if src[k] == "\\" and k + 1 < n:
                            k += 2
                            continue
                        k += 1
                        if src[k - 1] == '"':
                            break
                    desc = _unquote_nix_str(src[str_pos:k])
                    end_pos = k
                full_path = ".".join(path_stack + lhs_parts)
                if full_path.startswith("options."):
                    full_path = full_path[len("options.") :]
                schema[full_path] = {"type": "bool", "kind": "switch", "desc": desc}
                semi = _skip_nix_ws_and_comments(src, end_pos)
                i = semi + 1 if semi < n and src[semi] == ";" else end_pos
                continue

            # Nested attrset `{ ... }`
            if j < n and src[j] == "{":
                path_stack.extend(lhs_parts)
                frame_sizes.append(len(lhs_parts))
                i = j + 1
                continue

            # Fallback: skip statement to ';'
            k = j
            depth_p = depth_b = depth_k = 0
            in_ml = False
            while k < n:
                c = src[k]
                if in_ml:
                    if src[k : k + 2] == "''":
                        nxt = src[k + 2 : k + 3]
                        if nxt in ("'", "\\"):
                            k = min(n, k + 3)
                            continue
                        if nxt == "$":
                            k += 2
                            continue
                        in_ml = False
                        k += 2
                        continue
                    k += 1
                    continue
                if src[k : k + 2] == "''":
                    in_ml = True
                    k += 2
                    continue
                if c == '"':
                    k += 1
                    while k < n:
                        if src[k] == "\\" and k + 1 < n:
                            k += 2
                            continue
                        k += 1
                        if src[k - 1] == '"':
                            break
                    continue
                if c == "#":
                    nl = src.find("\n", k)
                    k = n if nl == -1 else nl + 1
                    continue
                if c == "(":
                    depth_p += 1
                elif c == ")":
                    depth_p = max(0, depth_p - 1)
                elif c == "{":
                    depth_b += 1
                elif c == "}":
                    depth_b = max(0, depth_b - 1)
                elif c == "[":
                    depth_k += 1
                elif c == "]":
                    depth_k = max(0, depth_k - 1)
                elif c == ";" and depth_p == 0 and depth_b == 0 and depth_k == 0:
                    k += 1
                    break
                k += 1
            i = k
    except Exception:
        pass
    return schema
