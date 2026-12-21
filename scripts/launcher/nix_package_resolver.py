#!/usr/bin/env python3
"""
BalonixOS — Fast Nixpkgs Fuzzy Resolver & Capability Recipe Matcher
Resolves colloquial application names, Wayland-optimized aliases, and typo-tolerant
package requests in < 1 ms before triggering Flake checks or AST mutations.
"""

import difflib

# ── 1. Curated Wayland- & Desktop-Optimized Aliases ───────────────────────────
NIXPKGS_ALIASES = {
    # Discord: vesktop offers native Wayland PipeWire screenshare and audio
    "discord": "vesktop",
    "discord-ptb": "vesktop",
    "discord-canary": "vesktop",
    "webcord": "vesktop",

    # OBS & Multimedia
    "obs": "obs-studio",
    "obs-project": "obs-studio",
    "kdenlive": "kdePackages.kdenlive",
    "losslesscut": "losslesscut-bin",
    "vlc": "vlc",
    "mpv": "mpv",

    # Editors & IDEs
    "code": "vscode",
    "visual-studio-code": "vscode",
    "vs-code": "vscode",
    "codium": "vscodium",
    "sublime": "sublime4",
    "sublime-text": "sublime4",

    # Browsers
    "chrome": "google-chrome",
    "chromium-browser": "chromium",
    "edge": "microsoft-edge",

    # Creative & Design
    "gimp": "gimp",
    "inkscape": "inkscape",
    "krita": "krita",
    "blender": "blender",
    "meshlab": "meshlab",

    # Audio & Sound
    "audacity": "audacity",
    "ardour": "ardour",
    "carla": "carla",
    "tenacity": "tenacity",
    "pavucontrol": "pavucontrol",

    # Gaming & Launchers
    "minecraft": "prismlauncher",
    "prism": "prismlauncher",
    "steam": "steam",
    "heroic": "heroic",
    "lutris": "lutris",

    # CLI & Utilities
    "neofetch": "fastfetch",
    "terminal": "ghostty",
    "htop": "htop",
    "btop": "btop",
    "office": "libreoffice",
    "word": "libreoffice",
    "excel": "libreoffice"
}

# ── 2. Verified Standard Nixpkgs Pool for Desktop & CLI ───────────────────────
KNOWN_NIXPKGS = {
    # System & Monitor
    "btop", "htop", "fastfetch", "nvtopPackages.nvidia", "glances", "bottom",
    "tree", "jq", "yq", "ripgrep", "fd", "bat", "eza", "fzf", "zoxide", "starship",
    "tmux", "zellij", "git", "gh", "curl", "wget", "rsync", "p7zip", "unzip",
    
    # Editors
    "neovim", "helix", "nano", "vscode", "vscodium", "zed-editor",
    
    # Terminals
    "ghostty", "kitty", "alacritty", "foot",
    
    # Desktop Apps
    "firefox", "chromium", "google-chrome", "brave", "tor-browser", "thunderbird",
    "libreoffice", "evince", "zathura", "mpv", "vlc", "imv", "feh",
    "vesktop", "telegram-desktop", "signal-desktop", "element-desktop",
    "spotify", "prismlauncher", "steam", "heroic", "lutris", "mangohud", "gamemode",
    "filelight", "nautilus", "thunar", "peazip", "keepassxc",
    
    # Creative & Media
    "obs-studio", "kdePackages.kdenlive", "losslesscut-bin", "handbrake", "mediainfo",
    "ffmpeg-full", "inkscape", "gimp", "krita", "blender", "ardour", "carla",
    "audacity", "tenacity", "easyeffects", "lsp-plugins", "pavucontrol", "deepfilternet",
    "font-manager", "color-picker", "oxipng", "imagemagick"
}

# ── 3. Capability Workstation Recipes Mapping ──────────────────────────────────
CAPABILITY_RECIPES = {
    "streaming": {
        "recipe_option": "balonix.recipes.streaming.enable",
        "title": "Streaming & OBS Workstation",
        "keywords": ["streaming", "streamen", "obs setup", "twitch", "youtube stream", "broadcast", "screen recording"],
        "description": "OBS Studio mit Wayland-Plugins, Hardware NVENC/VA-API und vollständigen Codecs."
    },
    "audioStudio": {
        "recipe_option": "balonix.recipes.audioStudio.enable",
        "title": "Pro Audio & Studio Sound Stack",
        "keywords": ["audio", "audiostudio", "audio studio", "pro audio", "spatial audio", "surround audio", "daw", "musikproduktion", "recording studio"],
        "description": "Ardour DAW, Carla Plugin Host, LSP-Plugins und Low-Latency PipeWire Konfiguration."
    },
    "videoProduction": {
        "recipe_option": "balonix.recipes.videoProduction.enable",
        "title": "Video Editing & Post-Production Stack",
        "keywords": ["videoschnitt", "video editing", "video bearbeitung", "cutter", "film schnitt", "postproduktion", "color grading"],
        "description": "Kdenlive, LosslessCut, HandBrake, FFmpeg-Full und Frei0r Videoeffekte."
    },
    "animation3d": {
        "recipe_option": "balonix.recipes.animation3d.enable",
        "title": "3D Animation & VFX Render Workstation",
        "keywords": ["3d", "3d animation", "blender setup", "vfx", "rendering", "3d modeling", "cgi"],
        "description": "Blender 3D Suite, OpenImageDenoise KI-Denoiser und Vulkan Renderbeschleunigung."
    },
    "design": {
        "recipe_option": "balonix.recipes.design.enable",
        "title": "Vector & Graphic Design Creative Stack",
        "keywords": ["design", "grafik", "grafikdesign", "vektorgrafik", "vektor", "illustration", "mediengestaltung", "typografie", "fonts bundle"],
        "description": "Inkscape, GIMP, Krita, Schriften-Bundles und Farbmanagement (colord)."
    }
}


def match_capability_recipe(query: str):
    """
    Checks if the user query describes a complete creative capability workflow.
    Requires an explicit installation/activation verb to prevent hijacking searches
    like 'Ich brauche die Aufnahme' or 'Zeige mir das Design' (P-04).
    """
    q_lower = query.lower().strip()
    
    # 1. Action verb requirement (P-04 Verb Gate)
    install_verbs = {
        "installiere", "installieren", "install", "richte", "einrichten", "setup",
        "aktiviere", "aktivieren", "baue", "bauen", "mach mir", "bereitstellen"
    }
    has_verb = any(v in q_lower for v in install_verbs)
    is_exact_recipe_query = q_lower.startswith("recipe:") or q_lower.endswith("-recipe")
    
    if not has_verb and not is_exact_recipe_query:
        return None

    words = [w for w in q_lower.split() if w not in {"installiere", "installieren", "install", "richte", "einrichten", "baue", "bauen", "aktiviere", "aktivieren", "mache", "setup", "mir", "das", "den", "ein", "eine", "auf", "bereit"}]
    q_norm = " ".join(words)
    
    for recipe_id, info in CAPABILITY_RECIPES.items():
        for kw in info["keywords"]:
            if kw == q_norm or f" {kw} " in f" {q_norm} " or q_norm.startswith(kw) or q_norm.endswith(kw):
                return {
                    "matched": True,
                    "recipe_id": recipe_id,
                    "title": info["title"],
                    "recipe_option": info["recipe_option"],
                    "description": info["description"]
                }
    return None


STOP_WORDS = {
    "den", "die", "das", "der", "des", "dem",
    "ein", "eine", "einen", "einem", "einer", "eines",
    "mir", "dir", "uns", "bitte", "mal", "doch", "noch",
    "von", "vom", "zu", "zum", "zur", "in", "im", "aus",
    "port", "ports", "app", "anwendung", "programm", "paket", "software",
    "firewall", "freigabe", "netzwerk", "tcp", "udp"
}


def resolve_package(pkg_candidate: str):
    """
    Resolves a raw package candidate string into a verified Nixpkgs package name,
    handling exact matches, Wayland aliases, and typo fuzzy-matching without regex.
    """
    clean = pkg_candidate.lower().strip()
    if clean.startswith("pkgs."):
        clean = clean[5:]
    elif clean.startswith("nixpkgs."):
        clean = clean[8:]

    if not clean or clean in STOP_WORDS:
        return {
            "status": "invalid",
            "original": clean,
            "resolved": None,
            "note": f"Stop-Wort oder ungültiger Name '{clean}' ist kein Paket."
        }

    # 1. Alias Resolution (e.g. discord -> vesktop)
    if clean in NIXPKGS_ALIASES:
        resolved = NIXPKGS_ALIASES[clean]
        return {
            "status": "resolved_alias",
            "original": clean,
            "resolved": resolved,
            "note": f"Alias aufgelöst: '{clean}' → '{resolved}'"
        }

    # 2. Exact Match in Known Pool
    if clean in KNOWN_NIXPKGS:
        return {
            "status": "exact_match",
            "original": clean,
            "resolved": clean,
            "note": f"Exakter Treffer in Nixpkgs: '{clean}'"
        }

    # 3. Fuzzy Levenshtein / Difflib Match (e.g. btpo -> btop)
    all_targets = list(KNOWN_NIXPKGS.union(set(NIXPKGS_ALIASES.keys())))
    close = difflib.get_close_matches(clean, all_targets, n=1, cutoff=0.72)
    if close:
        match_candidate = close[0]
        final_pkg = NIXPKGS_ALIASES.get(match_candidate, match_candidate)
        return {
            "status": "fuzzy_corrected",
            "original": clean,
            "resolved": final_pkg,
            "note": f"Tippfehler korrigiert: '{clean}' → '{final_pkg}'"
        }

    # 4. Fallback (Pass-through if valid package name format)
    if all(c.isalnum() or c in "-_." for c in clean) and any(c.isalnum() for c in clean):
        return {
            "status": "unverified_pass_through",
            "original": clean,
            "resolved": clean,
            "note": f"Ungeprüftes Paket weitergeleitet: '{clean}'"
        }

    return {
        "status": "invalid",
        "original": clean,
        "resolved": None,
        "note": f"Ungültiger Paketname: '{clean}'"
    }


def analyze_software_intent(prompt: str):
    """
    High-level entry point: Analyzes user prompt for software requests,
    determining whether it is a capability recipe or an individual package.
    Zero-Regex parsing.
    """
    p = prompt.strip()
    p_lower = p.lower()

    # Network / Port queries must NEVER be hijacked as software packages!
    if any(k in p_lower for k in ["port", "ports", "firewall", "freigabe"]):
        return None

    # 1. Check Recipe first
    recipe = match_capability_recipe(p)
    if recipe:
        return {
            "type": "recipe",
            "recipe_id": recipe["recipe_id"],
            "title": recipe["title"],
            "recipe_option": recipe["recipe_option"],
            "description": recipe["description"]
        }

    # 2. Tokenize prompt into clean words without regex
    clean_chars = []
    for ch in p:
        if ch.isalnum() or ch in "-_.":
            clean_chars.append(ch)
        else:
            clean_chars.append(" ")
    words = "".join(clean_chars).split()
    words_lower = [w.lower() for w in words]

    uninstall_triggers = {"deinstalliere", "deinstallieren", "entferne", "entfernen", "lösche", "löschen", "lösch", "entfern", "uninstall", "remove"}
    install_triggers = {"installiere", "installieren", "hinzufügen", "install", "packe", "packen"}

    is_uninstall = any(t in words_lower for t in uninstall_triggers)
    is_install = any(t in words_lower for t in install_triggers)

    if is_uninstall or is_install:
        candidates = [
            w for w in words
            if w.lower() not in STOP_WORDS
            and w.lower() not in uninstall_triggers
            and w.lower() not in install_triggers
        ]
        if candidates:
            raw_pkg = candidates[0]
            res = resolve_package(raw_pkg)
            if res["status"] != "invalid" and res.get("resolved"):
                return {
                    "type": "package",
                    "action": "uninstall" if is_uninstall else "install",
                    "status": res["status"],
                    "original": res["original"],
                    "resolved": res["resolved"],
                    "note": res["note"]
                }

    return None


if __name__ == "__main__":
    import sys
    test_queries = [
        "installiere btpo",
        "installiere discord",
        "richte mir videoschnitt ein",
        "installiere das streaming setup",
        "installiere kdenlive",
        "installiere fastfetc"
    ]
    if len(sys.argv) > 1:
        test_queries = [sys.argv[1]]

    for t in test_queries:
        out = analyze_software_intent(t)
        print(f"Query: '{t}' -> Result: {out}")
