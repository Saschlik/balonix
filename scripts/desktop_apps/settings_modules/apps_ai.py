#!/usr/bin/env python3
"""
BalonixOS Settings Backend — Applications, Package Search, Themes, DND & AI Domain.
"""

import sys
import os
import re
import json
import time
import shutil
import subprocess
import urllib.request
from .common import (
    HOME_DIR, BALONIX_DIR, BALONIX_PERSONAL_DIR, CONFIG_DIR,
    CALENDAR_EVENTS_FILE, USER_PERSONA_FILE, ThemeDomain, read_matugen_palette,
    run_cmd, unique_paths
)

NIX_SEARCH_RESULTS_FILE = os.path.expanduser("~/.local/state/balonix/nix_search_results.json")


def _parse_nix_package_list(content: str) -> list:
    """Extract active Nix package tokens from personal or system package lists."""
    no_block_comments = re.sub(r"/\*.*?\*/", "", content, flags=re.DOTALL)
    clean = "\n".join(line.split("#", 1)[0] for line in no_block_comments.splitlines())
    pkgs = []
    list_pattern = re.compile(
        r"(?:balonix\.personal\.packages|environment\.systemPackages)\s*=\s*(?:with\s+[\w.]+\s*;\s*)?\["
    )
    token_pattern = re.compile(
        r"(?:[A-Za-z0-9_+-]+|\$\{[^}]+\})(?:\.(?:[A-Za-z0-9_+-]+|\$\{[^}]+\}))*"
    )
    for m in list_pattern.finditer(clean):
        depth = 1
        idx = m.end()
        n = len(clean)
        while idx < n and depth > 0:
            ch = clean[idx]
            if ch == "[":
                depth += 1
            elif ch == "]":
                depth -= 1
                if depth == 0:
                    break
            idx += 1
        body = clean[m.end():idx]
        for tok in body.split():
            if token_pattern.fullmatch(tok):
                pkgs.append(tok)
                if tok.startswith("pkgs.") and len(tok) > 5:
                    pkgs.append(tok[5:])
    return pkgs


def get_installed_agent_packages():
    """Read packages from installed-packages.nix and personal 02-packages.nix."""
    merged = []
    seen = set()

    def _add(pkg):
        if pkg and pkg not in seen:
            seen.add(pkg)
            merged.append(pkg)

    pkg_file = os.path.join(BALONIX_DIR, "system", "llm-agent", "installed-packages.nix")
    if os.path.exists(pkg_file):
        try:
            with open(pkg_file, "r", encoding="utf-8") as f:
                content = f.read()
            start_pattern = r"# ── Agent-installed packages \(start\) ─+"
            end_pattern = r"# ── Agent-installed packages \(end\) ─+"
            start_match = re.search(start_pattern, content)
            end_match = re.search(end_pattern, content)
            if start_match and end_match:
                block = content[start_match.end():end_match.start()]
                for line in block.splitlines():
                    line = line.split("#", 1)[0].strip()
                    if line:
                        _add(line)
        except Exception:
            pass

    personal_pkg_candidates = unique_paths(
        os.path.join(BALONIX_PERSONAL_DIR, "settings", "modules", "06-apps", "02-packages.nix"),
        os.path.join(BALONIX_DIR, "settings", "modules", "06-apps", "02-packages.nix"),
    )
    for personal_pkg_file in personal_pkg_candidates:
        if not os.path.exists(personal_pkg_file):
            continue
        try:
            with open(personal_pkg_file, "r", encoding="utf-8") as f:
                content = f.read()
            for pkg in _parse_nix_package_list(content):
                _add(pkg)
        except Exception:
            pass

    return merged


def _nix_store_drv_base(bin_path: str) -> str | None:
    """Extract the unversioned Nix store derivation name for an executable path."""
    real = os.path.realpath(bin_path)
    m_store = re.match(r"^/nix/store/[a-z0-9]{32}-([^/]+)(?:/|$)", real)
    if not m_store:
        return None
    drv_name = m_store.group(1)
    m_ver = re.match(r"^(.+?)-(\d.*)$", drv_name)
    return m_ver.group(1) if m_ver else drv_name


def _is_nix_pkg_installed(attr: str, pname: str, agent_pkgs: set[str]) -> tuple[bool, bool]:
    """Check whether a nixpkgs attribute is actually installed without pname collisions."""
    if attr and attr in agent_pkgs:
        return True, True

    if attr and "." not in attr and "/" not in attr:
        bin_path = shutil.which(attr)
        if bin_path:
            drv_base = _nix_store_drv_base(bin_path)
            if drv_base is None:
                return True, False
            if drv_base.lower() in (attr.lower(), f"{attr.lower()}-unstable"):
                return True, False

    if pname and pname != attr and "." not in pname and "/" not in pname:
        pname_bin = shutil.which(pname)
        if pname_bin:
            drv_base = _nix_store_drv_base(pname_bin)
            if drv_base is not None and drv_base.lower() == attr.lower():
                return True, False

    return False, False


def get_cached_nix_search_results():
    if not os.path.exists(NIX_SEARCH_RESULTS_FILE):
        return {"query": "", "results": [], "timestamp": 0}
    try:
        with open(NIX_SEARCH_RESULTS_FILE, "r", encoding="utf-8") as f:
            data = json.load(f)
        results = data.get("results")
        if isinstance(results, list) and results:
            agent_pkgs = set(get_installed_agent_packages())
            for item in results:
                if not isinstance(item, dict):
                    continue
                is_installed, is_agent = _is_nix_pkg_installed(
                    str(item.get("attr") or ""),
                    str(item.get("pname") or ""),
                    agent_pkgs,
                )
                item["isInstalled"] = is_installed
                item["isAgentManaged"] = is_agent
        return data
    except Exception:
        return {"query": "", "results": [], "timestamp": 0}


def search_nix_packages(query: str):
    """Search nixpkgs for applications and return sorted results with installation state."""
    query = query.strip()
    if not query:
        data = {"query": "", "results": [], "timestamp": time.time()}
        try:
            os.makedirs(os.path.dirname(NIX_SEARCH_RESULTS_FILE), exist_ok=True)
            with open(NIX_SEARCH_RESULTS_FILE, "w", encoding="utf-8") as f:
                json.dump(data, f)
        except Exception:
            pass
        return data

    agent_pkgs = set(get_installed_agent_packages())

    try:
        res = subprocess.run(
            ["nix", "search", "--json", "nixpkgs", query],
            capture_output=True,
            text=True,
            timeout=15
        )
        if res.returncode != 0:
            data = {"query": query, "results": [], "error": res.stderr.strip(), "timestamp": time.time()}
            try:
                os.makedirs(os.path.dirname(NIX_SEARCH_RESULTS_FILE), exist_ok=True)
                with open(NIX_SEARCH_RESULTS_FILE, "w", encoding="utf-8") as f:
                    json.dump(data, f)
            except Exception:
                pass
            return data

        raw_data = json.loads(res.stdout)
        q_low = query.lower()
        items = []
        for k, v in raw_data.items():
            attr = re.sub(r"^legacyPackages\.[^.]+\.", "", k)
            pname = v.get("pname", attr)
            desc = v.get("description", "")
            version = v.get("version", "")

            is_installed, is_agent = _is_nix_pkg_installed(attr, pname, agent_pkgs)

            if attr.lower() == q_low:
                score = 100
            elif pname.lower() == q_low:
                score = 85
            elif attr.lower().startswith(q_low) or pname.lower().startswith(q_low):
                score = 80
            elif q_low in attr.lower() or q_low in pname.lower():
                score = 60
            else:
                score = 20

            if "." in attr:
                score -= 25

            items.append({
                "score": score,
                "attr": attr,
                "pname": pname,
                "version": version,
                "description": desc,
                "isInstalled": is_installed,
                "isAgentManaged": is_agent
            })

        items.sort(key=lambda x: -x["score"])
        top_items = items[:30]

        result_data = {
            "query": query,
            "timestamp": time.time(),
            "results": top_items,
            "totalCount": len(items)
        }

        os.makedirs(os.path.dirname(NIX_SEARCH_RESULTS_FILE), exist_ok=True)
        with open(NIX_SEARCH_RESULTS_FILE, "w", encoding="utf-8") as f:
            json.dump(result_data, f, indent=2, ensure_ascii=False)

        return result_data
    except Exception as e:
        data = {"query": query, "results": [], "error": str(e), "timestamp": time.time()}
        try:
            os.makedirs(os.path.dirname(NIX_SEARCH_RESULTS_FILE), exist_ok=True)
            with open(NIX_SEARCH_RESULTS_FILE, "w", encoding="utf-8") as f:
                json.dump(data, f)
        except Exception:
            pass
        return data


def _read_mimeapps_default(*mime_types: str) -> str:
    """Resolve the default .desktop handler directly from XDG mimeapps.list files."""
    xdg_config = os.environ.get("XDG_CONFIG_HOME") or os.path.join(HOME_DIR, ".config")
    xdg_data = os.environ.get("XDG_DATA_HOME") or os.path.join(HOME_DIR, ".local", "share")
    candidates = [
        os.path.join(xdg_config, "mimeapps.list"),
        os.path.join(xdg_data, "applications", "mimeapps.list"),
        "/run/current-system/sw/share/applications/mimeapps.list",
        "/etc/xdg/mimeapps.list",
    ]
    defaults = {}
    for path in candidates:
        if not os.path.isfile(path):
            continue
        try:
            in_defaults = False
            with open(path, "r", encoding="utf-8", errors="ignore") as fh:
                for raw in fh:
                    line = raw.strip()
                    if not line or line.startswith("#"):
                        continue
                    if line.startswith("[") and line.endswith("]"):
                        in_defaults = (line == "[Default Applications]")
                        continue
                    if in_defaults and "=" in line:
                        k, v = line.split("=", 1)
                        k = k.strip()
                        v = v.split(";", 1)[0].strip()
                        if k and v and k not in defaults:
                            defaults[k] = v
        except OSError:
            continue

    for mt in mime_types:
        if mt in defaults:
            return defaults[mt]
    return ""


def get_applications_status():
    """Retrieve Flatpak installation status, installed apps, and default apps with available choices."""
    flatpak_installed = bool(shutil.which("flatpak"))
    apps = []
    if flatpak_installed:
        raw = run_cmd("flatpak list --app --columns=name,application,version 2>/dev/null")
        for line in raw.splitlines():
            parts = line.split("\t")
            if len(parts) >= 2:
                apps.append({
                    "name": parts[0].strip(),
                    "app_id": parts[1].strip(),
                    "version": parts[2].strip() if len(parts) > 2 else ""
                })

    # Anwendungen aller gesuchten Kategorien in einem einzigen Verzeichnis-Pass
    # aus den .desktop-Dateien lesen (vermeidet 4x I/O auf demselben Dateisystem).
    def _scan_categories(categories):
        dirs = [
            os.path.join(HOME_DIR, ".local", "share", "applications"),
            os.path.join(HOME_DIR, ".local", "share", "flatpak", "exports", "share", "applications"),
            "/var/lib/flatpak/exports/share/applications",
            os.path.join(os.environ.get("XDG_DATA_HOME", ""), "applications"),
            os.path.join(HOME_DIR, ".nix-profile", "share", "applications"),
            "/run/current-system/sw/share/applications",
        ]
        found = {cat: [] for cat in categories}
        seen = {cat: set() for cat in categories}
        seen_dirs = set()
        for app_dir in dirs:
            if not app_dir or not os.path.isdir(app_dir):
                continue
            real_dir = os.path.realpath(app_dir)
            if real_dir in seen_dirs:
                continue
            seen_dirs.add(real_dir)
            try:
                entries = sorted(os.listdir(app_dir))
            except OSError:
                continue
            for entry in entries:
                if not entry.endswith(".desktop"):
                    continue
                if all(entry in seen[cat] for cat in categories):
                    continue
                try:
                    with open(os.path.join(app_dir, entry), encoding="utf-8", errors="ignore") as fh:
                        text = fh.read()
                except OSError:
                    continue
                if "NoDisplay=true" in text:
                    continue
                matched = [cat for cat in categories if entry not in seen[cat] and cat in text]
                if not matched:
                    continue
                name = entry[:-len(".desktop")]
                for line in text.splitlines():
                    if line.startswith("Name=") and line[5:].strip():
                        name = line[5:].strip()
                        break
                item = {"id": entry, "name": name}
                for cat in matched:
                    seen[cat].add(entry)
                    found[cat].append(dict(item))
        return found

    cat_map = _scan_categories(("WebBrowser", "FileManager", "TextEditor", "IDE"))
    available_browsers = cat_map["WebBrowser"]

    cur_browser = _read_mimeapps_default("x-scheme-handler/http", "x-scheme-handler/https", "text/html")
    if not cur_browser:
        cur_browser = run_cmd("xdg-settings get default-web-browser 2>/dev/null")
    if not cur_browser:
        cur_browser = run_cmd("xdg-mime query default x-scheme-handler/http 2>/dev/null")

    # Der aktive Standard muss in der Auswahl stehen, auch wenn seine Datei
    # ungewöhnlich heißt — sonst kann die Oberfläche ihn nicht anzeigen.
    if cur_browser and not any(b["id"] == cur_browser for b in available_browsers):
        available_browsers.insert(0, {"id": cur_browser, "name": cur_browser})

    # Friendly browser name
    cur_browser_name = cur_browser
    for b in available_browsers:
        if b["id"] == cur_browser:
            cur_browser_name = b["name"]
            break

    available_fms = cat_map["FileManager"]

    cur_fm = _read_mimeapps_default("inode/directory")
    if not cur_fm:
        cur_fm = run_cmd("xdg-mime query default inode/directory 2>/dev/null") or ""
    if cur_fm and not any(f["id"] == cur_fm for f in available_fms):
        available_fms.insert(0, {"id": cur_fm, "name": cur_fm})
    cur_fm_name = cur_fm
    for f in available_fms:
        if f["id"] == cur_fm:
            cur_fm_name = f["name"]
            break

    available_editors = cat_map["TextEditor"]
    for ide_item in cat_map["IDE"]:
        if not any(e["id"] == ide_item["id"] for e in available_editors):
            available_editors.append(ide_item)
    cur_editor = _read_mimeapps_default("text/plain")
    if not cur_editor:
        cur_editor = run_cmd("xdg-mime query default text/plain 2>/dev/null") or ""
    if cur_editor and not any(e["id"] == cur_editor for e in available_editors):
        available_editors.insert(0, {"id": cur_editor, "name": cur_editor})

    return {
        "flatpakAvailable": flatpak_installed,
        "installedFlatpaks": apps,
        "defaultBrowser": cur_browser,
        "defaultBrowserName": cur_browser_name,
        "availableBrowsers": available_browsers,
        "defaultFileManager": cur_fm,
        "defaultFileManagerName": cur_fm_name,
        "availableFileManagers": available_fms,
        "defaultEditor": cur_editor,
        "availableEditors": available_editors,
        "defaultTerminal": "Ghostty",
        "agentManagedPackages": get_installed_agent_packages(),
        "nixSearch": get_cached_nix_search_results()
    }


def _discover_cursor_themes():
    """Scan standard icon directories for installed cursor themes."""
    dirs = [
        os.path.expanduser("~/.icons"),
        os.path.expanduser("~/.local/share/icons"),
        os.path.expanduser("~/.nix-profile/share/icons"),
        "/run/current-system/sw/share/icons",
        "/usr/share/icons",
    ]
    found = []
    seen = set()
    for base in dirs:
        if not os.path.isdir(base):
            continue
        try:
            for entry in sorted(os.listdir(base)):
                if entry in seen or entry.startswith(".") or entry == "default":
                    continue
                if os.path.isdir(os.path.join(base, entry, "cursors")):
                    seen.add(entry)
                    found.append(entry)
        except OSError:
            continue
    return found or ["Bibata-Modern-Classic", "Adwaita"]


def _read_matugen_palette():
    return read_matugen_palette()


def get_theme_status():
    """Retrieve active dark/light mode, matugen, font, and cursor settings."""
    cursor_themes = _discover_cursor_themes()
    palette = _read_matugen_palette()
    font_raw = run_cmd("dconf read /org/gnome/desktop/interface/font-name 2>/dev/null")
    font_str = font_raw.strip("'\"") if font_raw else "Iosevka Nerd Font 10"
    parts = font_str.rsplit(" ", 1)
    font_size_num = int(parts[1]) if (len(parts) == 2 and parts[1].isdigit()) else 10

    if ThemeDomain:
        st = dict(ThemeDomain.get_status())
        cur_ct = str(st.get("cursorTheme") or "Bibata-Modern-Classic")
        if cur_ct and cur_ct not in cursor_themes:
            cursor_themes.insert(0, cur_ct)
        st["availableCursorThemes"] = cursor_themes
        st["palette"] = palette
        st.setdefault("fontSize", font_size_num)
        return st

    state_file = os.path.join(CONFIG_DIR, "settings", "balo_theme", "state")
    mode = "dark"
    if os.path.exists(state_file):
        try:
            with open(state_file, "r") as f:
                if f.read().strip() == "1":
                    mode = "light"
        except Exception:
            pass

    font_raw = run_cmd("dconf read /org/gnome/desktop/interface/font-name 2>/dev/null")
    font_str = font_raw.strip("'\"") if font_raw else "Iosevka Nerd Font 10"
    
    parts = font_str.rsplit(" ", 1)
    if len(parts) == 2 and parts[1].isdigit():
        font_family = parts[0]
        font_size = parts[1]
    else:
        font_family = font_str
        font_size = "10"

    available_fonts = [
        "Iosevka Nerd Font",
        "Geist Mono",
        "JetBrainsMono Nerd Font",
        "Adwaita Sans",
        "Inter"
    ]

    cursor_size = run_cmd("dconf read /org/gnome/desktop/interface/cursor-size 2>/dev/null") or "24"
    try:
        cursor_size = int(cursor_size.strip())
    except ValueError:
        cursor_size = 24

    cursor_theme = run_cmd("dconf read /org/gnome/desktop/interface/cursor-theme 2>/dev/null").strip("'\"") or "Bibata-Modern-Classic"

    if cursor_theme and cursor_theme not in cursor_themes:
        cursor_themes.insert(0, cursor_theme)

    return {
        "mode": mode,
        "font": font_family,
        "fontSize": int(font_size) if str(font_size).isdigit() else 10,
        "availableFonts": available_fonts,
        "cursorSize": cursor_size,
        "cursorTheme": cursor_theme,
        "availableCursorThemes": cursor_themes,
        "palette": palette,
    }


def get_dnd_status():
    """Check DND state, calendar automation settings, and Notes Vault stats."""
    calendar_auto = True
    sync_sources = []
    last_sync = None
    events_count = 0
    if os.path.exists(CALENDAR_EVENTS_FILE):
        try:
            with open(CALENDAR_EVENTS_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                if isinstance(data, dict):
                    events_count = len(data.get("events", []))
                    if "settings" in data:
                        calendar_auto = data["settings"].get("dndAutomationEnabled", True)
                        sync_sources = data["settings"].get("syncSources", [])
                        last_sync = data["settings"].get("lastSyncRun", None)
        except Exception:
            pass

    notes_count = 0
    last_vault_sync = None
    try:
        from balo_engine.domains.calendar_notes import CalendarNotesDomain
        nd = CalendarNotesDomain.load_notes_data()
        notes_count = len(nd.get("notes", []))
        last_vault_sync = nd.get("lastVaultSync")
    except Exception:
        pass

    return {
        "calendarDnd": calendar_auto,
        "syncSources": sync_sources,
        "lastSyncRun": last_sync,
        "eventsCount": events_count,
        "notesCount": notes_count,
        "lastVaultSync": last_vault_sync,
    }


def _load_recipe_talents(dirs=None):
    """Talent-Rezepte aus talents.d (Nutzer überschreibt System).

    Gleiches JSON-Schema wie der deterministische Rust-Reflex in
    system/llm-agent/orchestrator/src/harness/layer6_talents/recipes.rs.
    Nur lesend: die Ausführung liegt ausschließlich beim Harness.
    """
    if dirs is None:
        dirs = [
            os.path.expanduser("~/.config/balonix/talents.d"),
            "/etc/balonix/talents.d",
        ]
    seen = {}
    for d in dirs:
        if not os.path.isdir(d):
            continue
        for name in sorted(os.listdir(d)):
            if not name.endswith(".json"):
                continue
            try:
                with open(os.path.join(d, name), "r", encoding="utf-8") as f:
                    rec = json.load(f)
            except Exception:
                continue
            if not isinstance(rec, dict):
                continue
            rid = str(rec.get("id") or "")
            if rid and rid not in seen:
                seen[rid] = {
                    "id": rid,
                    "title": str(rec.get("title_de") or rid),
                    "zone": str(rec.get("zone") or ""),
                    "readOnly": bool(rec.get("read_only")),
                }
    return list(seen.values())


def get_ai_status():
    """Check AI runtime (llama-server) status, installed GGUF models, Balo persona, MCP servers, and task history."""
    llama_active = False
    available_models = []
    
    # Check llama-server health
    try:
        req = urllib.request.Request("http://127.0.0.1:8089/health")
        with urllib.request.urlopen(req, timeout=1.0) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            if data.get("status") == "ok":
                llama_active = True
    except Exception:
        pass

    # Discover local GGUF models
    for model_dir in [os.path.expanduser("~/.local/share/balonix/models"), os.path.expanduser("~/models")]:
        if os.path.isdir(model_dir):
            for root, _, files in os.walk(model_dir):
                for f in files:
                    if f.endswith(".gguf"):
                        full_p = os.path.join(root, f)
                        try:
                            size_gb = round(os.path.getsize(full_p) / (1024 ** 3), 2)
                        except Exception:
                            size_gb = 0.0
                        available_models.append({"name": f, "size_gb": size_gb, "path": full_p})

    # Read Balo Persona & Settings
    fallback_persona_file = os.path.join(BALONIX_DIR, "settings", "ai_persona.json")
    persona_file = USER_PERSONA_FILE if os.path.exists(USER_PERSONA_FILE) else fallback_persona_file
    persona = {
        "agent_name": "Balo",
        "preferred_model": "auto",
        "hardware_mode": "creator",
        "response_length": "balanced",
        "tone": "studio",
        "custom_instructions": "",
        "disclaimer_policy": "always_preview",
        "talents": {"search": True, "niri": True, "execute": True, "declare": True, "mcp": True},
        "stt": {"enabled": True, "model": "small", "language": "auto", "auto_pause_media": True},
        "tts": {
            "enabled": True,
            "voice": "de_DE-thorsten-medium",
            "speed": 1.0,
            "auto_speak_on_voice": True,
            "auto_pause_media": False,
        },
        "indexed_folders": ["~/Notizen", "~/Dokumente", "~/Projekte", "~/balonixOS/docs"],
    }
    if os.path.exists(persona_file):
        try:
            with open(persona_file, "r", encoding="utf-8") as pf:
                loaded_p = json.load(pf)
                if isinstance(loaded_p, dict):
                    default_stt = dict(persona["stt"])
                    default_tts = dict(persona["tts"])
                    persona.update(loaded_p)
                    if isinstance(loaded_p.get("stt"), dict):
                        default_stt.update(loaded_p["stt"])
                        persona["stt"] = default_stt
                    if isinstance(loaded_p.get("tts"), dict):
                        default_tts.update(loaded_p["tts"])
                        persona["tts"] = default_tts
        except Exception:
            pass

    # Read MCP Servers from MCPHub
    mcp_servers = []
    try:
        from balo_engine.mcp_hub import MCPHub
        mcp_servers = MCPHub.get_servers_status()
    except Exception:
        pass

    # Read active task
    runtime_dir = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    active_task_file = os.path.join(runtime_dir, "balonix", "active_task.json")
    active_task = None
    if os.path.exists(active_task_file):
        try:
            with open(active_task_file, "r", encoding="utf-8") as f:
                active_task = json.load(f)
        except Exception:
            pass

    # Read active task log (last 60 lines)
    active_task_log = ""
    if active_task and active_task.get("log_file") and os.path.exists(active_task["log_file"]):
        try:
            with open(active_task["log_file"], "r", encoding="utf-8") as lf:
                lines = lf.readlines()
                active_task_log = "".join(lines[-60:])
        except Exception:
            pass

    # Read history
    history_file = os.path.expanduser("~/.local/state/balonix/agent_history.json")
    history = []
    if os.path.exists(history_file):
        try:
            with open(history_file, "r", encoding="utf-8") as hf:
                history = json.load(hf)
        except Exception:
            pass

    # Harness daemon, configuration, and undo stack
    harness_active = (run_cmd("systemctl --user is-active balonix-harness.service 2>/dev/null") == "active")
    harness_socket = (
        os.path.exists(os.path.join(runtime_dir, "balonix-harness.sock"))
        or os.path.exists(os.path.join(runtime_dir, "balonix", "harness.sock"))
        or os.path.exists(os.path.expanduser("~/.local/state/balonix/balonix-harness.sock"))
    )
    harness_config_file = os.path.expanduser("~/.local/share/balonix/state/harness_config.json")
    harness_config = {"show_routing_telemetry": True}
    if os.path.exists(harness_config_file):
        try:
            with open(harness_config_file, "r", encoding="utf-8") as cf:
                loaded_cfg = json.load(cf)
                if isinstance(loaded_cfg, dict):
                    harness_config.update(loaded_cfg)
        except Exception:
            pass

    undo_file = os.path.expanduser("~/.local/share/balonix/state/undo_history.json")
    undo_count = 0
    last_undo_summary = ""
    if os.path.exists(undo_file):
        try:
            with open(undo_file, "r", encoding="utf-8") as uf:
                loaded_undo = json.load(uf)
            if isinstance(loaded_undo, list) and loaded_undo:
                undo_count = len(loaded_undo)
                last_tx = loaded_undo[-1]
                if isinstance(last_tx, dict):
                    last_undo_summary = str(last_tx.get("summary") or "")
        except Exception:
            pass

    return {
        "llamaRunning": llama_active,
        "harnessActive": harness_active,
        "harnessSocket": harness_socket,
        "harnessConfig": harness_config,
        "undoCount": undo_count,
        "lastUndoSummary": last_undo_summary,
        "availableModels": available_models,
        "persona": persona,
        "mcpServers": mcp_servers,
        "recipeTalents": _load_recipe_talents(),
        "activeTask": active_task,
        "activeTaskLog": active_task_log,
        "history": history
    }
