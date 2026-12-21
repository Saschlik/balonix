"""Desktop entry indexing and icon path resolution for Balonix Launcher."""

from __future__ import annotations

import getpass
import glob
import json
import os

icon_index = None


def _get_dirs_mtime_sig(dirs):
    sig = []
    for d in dirs:
        try:
            st = os.stat(os.path.realpath(d))
            sig.append(f"{d}:{int(st.st_mtime)}")
        except OSError:
            sig.append(f"{d}:0")
    return "|".join(sig)


def _launcher_cache_path(name):
    runtime = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
    cdir = os.path.join(runtime, "balonix")
    os.makedirs(cdir, exist_ok=True)
    return os.path.join(cdir, name)


def get_icon_index():
    """
    Builds a fast in-memory + tmpfs-cached map from icon name stem to full file path on disk.
    Avoids re-walking thousands of files in /run/current-system/sw/share/icons on every CLI invocation.
    """
    global icon_index
    if icon_index is not None:
        return icon_index

    username = getpass.getuser()
    icon_dirs = [
        "/run/current-system/sw/share/icons",
        f"/etc/profiles/per-user/{username}/share/icons",
        os.path.expanduser("~/.local/share/icons"),
        os.path.expanduser("~/.nix-profile/share/icons"),
        os.path.expanduser("~/.local/share/flatpak/exports/share/icons"),
        "/var/lib/flatpak/exports/share/icons",
        "/run/current-system/sw/share/pixmaps",
    ]
    sig = _get_dirs_mtime_sig(icon_dirs)
    cache_file = _launcher_cache_path("icon_index_cache.json")
    if os.path.isfile(cache_file):
        try:
            with open(cache_file, "r", encoding="utf-8") as fh:
                cached = json.load(fh)
            if isinstance(cached, dict) and cached.get("sig") == sig and isinstance(cached.get("index"), dict):
                icon_index = cached["index"]
                return icon_index
        except Exception:
            pass

    index = {}
    for idir in icon_dirs:
        if not os.path.exists(idir):
            continue
        for root, _dirs, files in os.walk(idir):
            for f in files:
                if f.endswith((".png", ".svg", ".xpm")):
                    stem = os.path.splitext(f)[0].lower()
                    if stem not in index or f.endswith(".svg"):
                        index[stem] = os.path.join(root, f)

    icon_index = index
    try:
        tmp_f = cache_file + f".{os.getpid()}.tmp"
        with open(tmp_f, "w", encoding="utf-8") as fh:
            json.dump({"sig": sig, "index": index}, fh)
        os.replace(tmp_f, cache_file)
    except Exception:
        pass
    return icon_index


def resolve_icon_path(icon_name):
    """Resolves an icon name to a file:// URL."""
    if not icon_name:
        return ""
    if os.path.isabs(icon_name) and os.path.isfile(icon_name):
        return "file://" + icon_name

    idx = get_icon_index()
    path = idx.get(icon_name.lower())
    if path:
        return "file://" + path

    for idir in [
        "/run/current-system/sw/share/pixmaps",
        "/run/current-system/sw/share/icons/hicolor/scalable/apps",
        "/run/current-system/sw/share/icons/hicolor/48x48/apps",
    ]:
        cand = os.path.join(idir, icon_name)
        if os.path.isfile(cand):
            return "file://" + cand

    return ""


def parse_desktop_file(filepath):
    """Parses a .desktop file and returns key-value pairs under [Desktop Entry]."""
    entry = {}
    current_group = None
    try:
        with open(filepath, "r", encoding="utf-8", errors="ignore") as fh:
            for line in fh:
                line = line.strip()
                if not line or line.startswith("#"):
                    continue
                if line.startswith("[") and line.endswith("]"):
                    current_group = line[1:-1]
                    continue
                if current_group == "Desktop Entry":
                    if "=" in line:
                        key, val = line.split("=", 1)
                        key = key.strip()
                        val = val.strip()
                        if key not in entry:
                            entry[key] = val
    except Exception:
        pass
    return entry


def get_all_desktop_entries():
    """Finds and parses all .desktop files from standard application directories (cached in tmpfs by mtime)."""
    username = getpass.getuser()
    dirs = [
        os.path.expanduser("~/.local/share/applications"),
        os.path.expanduser("~/.nix-profile/share/applications"),
        f"/etc/profiles/per-user/{username}/share/applications",
        "/run/current-system/sw/share/applications",
    ]
    sig = _get_dirs_mtime_sig(dirs)
    cache_file = _launcher_cache_path("desktop_entries_cache.json")
    if os.path.isfile(cache_file):
        try:
            with open(cache_file, "r", encoding="utf-8") as fh:
                cached = json.load(fh)
            if isinstance(cached, dict) and cached.get("sig") == sig and isinstance(cached.get("entries"), list):
                return cached["entries"]
        except Exception:
            pass

    entries = []
    seen_ids = set()
    seen_signatures = set()
    for d in dirs:
        if not os.path.isdir(d):
            continue
        for f in glob.glob(os.path.join(d, "*.desktop")):
            file_id = os.path.basename(f)
            if file_id in seen_ids:
                continue

            info = parse_desktop_file(f)
            if not info or info.get("NoDisplay") == "true":
                continue
            name = info.get("Name")
            if not name:
                continue

            exec_cmd = info.get("Exec", "")
            sig_key = (name.strip().lower(), exec_cmd.strip())
            if sig_key in seen_signatures:
                continue

            seen_ids.add(file_id)
            seen_signatures.add(sig_key)

            icon = info.get("Icon", "")
            desc = info.get("Comment", "")
            generic_name = info.get("GenericName", "")
            keywords = info.get("Keywords", "")

            icon_url = resolve_icon_path(icon)
            icon_json = {"Name": icon} if icon else None

            entries.append({
                "id": -1,
                "name": name,
                "generic_name": generic_name,
                "keywords": keywords,
                "description": desc[:200],
                "icon": icon_json,
                "icon_path": icon_url,
                "exec": exec_cmd,
                "file": f,
            })

    try:
        tmp_f = cache_file + f".{os.getpid()}.tmp"
        with open(tmp_f, "w", encoding="utf-8") as fh:
            json.dump({"sig": sig, "entries": entries}, fh)
        os.replace(tmp_f, cache_file)
    except Exception:
        pass
    return entries


def build_desktop_map():
    """Builds a lookup mapping from names, icons, and base filenames to the .desktop file path."""
    username = getpass.getuser()
    dirs = [
        os.path.expanduser("~/.local/share/applications"),
        os.path.expanduser("~/.nix-profile/share/applications"),
        f"/etc/profiles/per-user/{username}/share/applications",
        "/run/current-system/sw/share/applications",
    ]
    sig = _get_dirs_mtime_sig(dirs)
    cache_file = _launcher_cache_path("desktop_map_cache.json")
    if os.path.isfile(cache_file):
        try:
            with open(cache_file, "r", encoding="utf-8") as fh:
                cached = json.load(fh)
            if isinstance(cached, dict) and cached.get("sig") == sig and isinstance(cached.get("map"), dict):
                return cached["map"]
        except Exception:
            pass

    desktop_map = {}
    for d in dirs:
        if not os.path.isdir(d):
            continue
        for f in glob.glob(os.path.join(d, "*.desktop")):
            base = os.path.basename(f)[:-8]
            desktop_map[base.lower()] = f

            info = parse_desktop_file(f)
            if info:
                name = info.get("Name")
                if name:
                    desktop_map[name.lower()] = f
                    desktop_map[name.lower().replace(" ", "-")] = f
                icon = info.get("Icon")
                if icon:
                    desktop_map[icon.lower()] = f

    try:
        tmp_f = cache_file + f".{os.getpid()}.tmp"
        with open(tmp_f, "w", encoding="utf-8") as fh:
            json.dump({"sig": sig, "map": desktop_map}, fh)
        os.replace(tmp_f, cache_file)
    except Exception:
        pass
    return desktop_map


def is_safe_desktop_path(filepath):
    """Ensures the given filepath resides within approved application directories or immutable Nix store."""
    if not filepath:
        return False
    username = getpass.getuser()
    allowed_dirs = [
        "/run/current-system/sw/share/applications",
        f"/etc/profiles/per-user/{username}/share/applications",
        os.path.expanduser("~/.local/share/applications"),
        os.path.expanduser("~/.nix-profile/share/applications"),
        "/nix/store",
        "/usr/share/applications",
    ]
    try:
        norm_path = os.path.abspath(filepath)
        for adir in allowed_dirs:
            norm_adir = os.path.abspath(adir)
            if norm_path == norm_adir or norm_path.startswith(norm_adir + os.sep):
                return True
        real_path = os.path.realpath(filepath)
        for adir in allowed_dirs:
            real_adir = os.path.realpath(adir)
            if real_path == real_adir or real_path.startswith(real_adir + os.sep):
                return True
        if real_path.startswith("/nix/store/") and real_path.endswith(".desktop"):
            return True
    except Exception:
        pass
    return False


def get_app_icon_url(app_id):
    if not app_id:
        return ""
    app_id_clean = app_id.lower().strip()
    path = resolve_icon_path(app_id_clean)
    if path:
        return path
    m = build_desktop_map()
    dt = m.get(app_id_clean)
    if not dt and "." in app_id_clean:
        # e.g. com.mitchellh.ghostty -> ghostty
        dt = m.get(app_id_clean.split(".")[-1])
    if dt:
        info = parse_desktop_file(dt)
        icon_name = info.get("Icon")
        if icon_name:
            path = resolve_icon_path(icon_name)
            if path:
                return path
    return ""
