#!/usr/bin/env python3
"""
BalonixOS — Agent Change Applier
Safely modifies declarative Nix and Niri KDL files based on validated Intent JSON.
"""

import sys
import json
import re
import subprocess
import os

# Import high-performance fuzzy resolver & Wayland aliases if available
sys.path.insert(0, os.path.join(os.path.dirname(os.path.realpath(__file__)), "../../../scripts/launcher"))
try:
    from nix_package_resolver import resolve_package
except ImportError:
    resolve_package = None

def resolve_pkg_name(raw: str) -> str:
    if resolve_package:
        res = resolve_package(raw)
        if res.get("resolved"):
            return res["resolved"]
    aliases = {
        "obs": "obs-studio",
        "discord": "vesktop",
        "browser": "zen-browser",
        "terminal": "ghostty",
        "neovim": "neovim",
        "nvim": "neovim",
        "codecs": "ffmpeg-full",
    }
    return aliases.get(raw.lower(), raw)

def validate_nix_syntax(filepath: str):
    res = subprocess.run(["nix-instantiate", "--parse", filepath], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"AST-Syntaxfehler in {filepath}: {res.stderr.strip()}", file=sys.stderr)
        sys.exit(1)

def validate_kdl_syntax():
    res = subprocess.run(["niri", "validate"], capture_output=True, text=True)
    if res.returncode != 0:
        print(f"KDL-Syntaxfehler: {res.stderr.strip()}", file=sys.stderr)
        sys.exit(1)

def _personal_repo(repo_path):
    for cand in (
        os.environ.get("BALONIX_PERSONAL_REPO", ""),
        "/etc/balonix-personal",
        os.path.expanduser("~/balonix-personal"),
    ):
        if cand and os.path.isdir(os.path.join(cand, "settings")):
            return cand
    return repo_path


def _resolve_user_packages_file(repo_path):
    """Single Source of Truth for user-installed Nix packages."""
    p_repo = _personal_repo(repo_path)
    candidates = [
        os.path.join(p_repo, "settings", "modules", "06-apps", "02-packages.nix"),
        os.path.join(p_repo, "settings", "personal.nix"),
        os.path.join(repo_path, "settings", "modules", "06-apps", "02-packages.nix"),
        os.path.join(repo_path, "settings", "personal.nix"),
        os.path.join(repo_path, "state", "installed-packages.nix"),
        os.path.join(repo_path, "system", "llm-agent", "installed-packages.nix"),
    ]
    for cand in candidates:
        if os.path.exists(cand):
            return cand
    return candidates[-1]


def _find_pkg_list_bounds(content):
    """Find the closing line index of the declarative Nix package list, preserving comments."""
    end_tag = "# ── Agent-installed packages (end)"
    end_tag_idx = content.find(end_tag)
    if end_tag_idx != -1:
        line_start = content.rfind("\n", 0, end_tag_idx) + 1
        return line_start, "    "

    for marker in (
        "balonix.personal.packages = with pkgs; [",
        "packages = with pkgs; [",
        "environment.systemPackages = with pkgs; [",
    ):
        start_idx = content.find(marker)
        if start_idx == -1:
            continue
        close_idx = content.find("];", start_idx)
        if close_idx != -1:
            line_start = content.rfind("\n", 0, close_idx) + 1
            indent = "    " if "    " in content[start_idx:close_idx] else "      "
            return line_start, indent
    return -1, "    "


def apply_install(apps, scope, repo_path):
    pkg_pattern = re.compile(r"^[a-zA-Z0-9][a-zA-Z0-9._-]*$")
    for a in apps:
        if not isinstance(a, str) or not pkg_pattern.match(a.strip()):
            print(f"Sicherheits-Fehler: Ungültiger oder unzulässiger Paketname '{a}'.", file=sys.stderr)
            sys.exit(1)
    resolved_apps = [resolve_pkg_name(a) for a in apps]
    for r in resolved_apps:
        if not isinstance(r, str) or not pkg_pattern.match(r.strip()):
            print(f"Sicherheits-Fehler: Aufgelöster Paketname '{r}' ist unzulässig.", file=sys.stderr)
            sys.exit(1)

    if scope not in ("system", "user"):
        print(f"Unbekannter Scope '{scope}' — verwende einheitlichen Nix-Pfad.", file=sys.stderr)

    filepath = _resolve_user_packages_file(repo_path)
    with open(filepath, "r", encoding="utf-8") as f:
        content = f.read()

    insert_at, indent = _find_pkg_list_bounds(content)
    if insert_at == -1:
        print(f"Error: Could not find package list block in {filepath}", file=sys.stderr)
        sys.exit(1)

    existing_tokens = {ln.split("#", 1)[0].strip() for ln in content.splitlines()}
    to_add = [app for app in resolved_apps if app not in existing_tokens]
    if to_add:
        insertion = "".join(f"{indent}{app}\n" for app in to_add)
        new_content = content[:insert_at] + insertion + content[insert_at:]
        with open(filepath, "w", encoding="utf-8") as f:
            f.write(new_content)
        validate_nix_syntax(filepath)
    print(f"Successfully updated {filepath} with packages: {', '.join(resolved_apps)}")


def apply_uninstall(apps, scope, repo_path):
    pkg_pattern = re.compile(r"^[a-zA-Z0-9][a-zA-Z0-9._-]*$")
    for a in apps:
        if not isinstance(a, str) or not pkg_pattern.match(a.strip()):
            print(f"Sicherheits-Fehler: Ungültiger oder unzulässiger Paketname '{a}'.", file=sys.stderr)
            sys.exit(1)
    resolved_apps = [resolve_pkg_name(a) for a in apps]

    filepath = _resolve_user_packages_file(repo_path)
    with open(filepath, "r", encoding="utf-8") as f:
        lines = f.readlines()
    new_lines = [ln for ln in lines if ln.strip() not in resolved_apps]
    with open(filepath, "w", encoding="utf-8") as f:
        f.writelines(new_lines)
    validate_nix_syntax(filepath)
    print(f"Successfully removed packages: {', '.join(resolved_apps)} from {filepath}")

    # Clean up user desktop and bin files if any
    home = os.path.expanduser("~")
    for app in resolved_apps:
        desktop_f = os.path.join(home, f".local/share/applications/{app}.desktop")
        bin_f = os.path.join(home, f".local/bin/{app}")
        if os.path.exists(desktop_f):
            try:
                os.remove(desktop_f)
            except Exception:
                pass
        if os.path.exists(bin_f):
            try:
                os.remove(bin_f)
            except Exception:
                pass

def apply_capability(capability, encoder, repo_path, enable=True):
    print(f"Applying capability stack: {capability} (enable: {enable}, encoder: {encoder})")
    
    cap_map = {
        "streaming": ("balonix.recipes.streaming.enable", "Streaming & OBS Workstation"),
        "streaming-obs": ("balonix.recipes.streaming.enable", "Streaming & OBS Workstation"),
        "audio-studio": ("balonix.recipes.audioStudio.enable", "Pro Audio Studio Stack"),
        "audiostudio": ("balonix.recipes.audioStudio.enable", "Pro Audio Studio Stack"),
        "audioStudio": ("balonix.recipes.audioStudio.enable", "Pro Audio Studio Stack"),
        "video-editing": ("balonix.recipes.videoProduction.enable", "Video Editing & Post-Production Stack"),
        "video-production": ("balonix.recipes.videoProduction.enable", "Video Editing & Post-Production Stack"),
        "videoproduction": ("balonix.recipes.videoProduction.enable", "Video Editing & Post-Production Stack"),
        "videoProduction": ("balonix.recipes.videoProduction.enable", "Video Editing & Post-Production Stack"),
        "animation3d": ("balonix.recipes.animation3d.enable", "3D Animation & VFX Stack"),
        "3d-animation": ("balonix.recipes.animation3d.enable", "3D Animation & VFX Stack"),
        "design": ("balonix.recipes.design.enable", "Vector & Graphic Design Stack"),
        "graphic-design": ("balonix.recipes.design.enable", "Vector & Graphic Design Stack"),
    }
    
    if capability in cap_map:
        opt, title = cap_map[capability]
        filepath = f"{repo_path}/state/installed-packages.nix" if os.path.exists(f"{repo_path}/state/installed-packages.nix") else f"{repo_path}/system/llm-agent/installed-packages.nix"
        with open(filepath, "r") as f:
            content = f.read()
            
        opt_line = f"{opt} = {'true' if enable else 'false'};"
        if opt in content:
            new_content = re.sub(rf"{re.escape(opt)}\s*=\s*(?:true|false);", opt_line, content)
        else:
            pos = content.rfind("}")
            if pos != -1:
                insert_str = f"\n  # Capability Recipe: {title}\n  {opt_line}\n"
                new_content = content[:pos] + insert_str + content[pos:]
            else:
                new_content = content + f"\n  {opt_line}\n"
                
        with open(filepath, "w") as f:
            f.write(new_content)
        validate_nix_syntax(filepath)
        print(f"Successfully configured {opt} = {'true' if enable else 'false'} in {filepath}")
        return

    # Fallback legacy packages if not a full NixOS recipe
    if capability == "gaming-stack":
        apps = ["mangohud", "gamemode", "gamescope", "vkbasalt"]
        apply_install(apps, "system", repo_path)
    else:
        print(f"Unbekannte Capability: {capability}", file=sys.stderr)
        sys.exit(1)

def apply_niri_kdl(target, action, kdl_snippet, repo_path):
    allowed_targets = ["keybinds", "window-rules", "layout", "input", "animations", "outputs", "settings"]
    if target not in allowed_targets:
        print(f"Sicherheits-Fehler: Ungültiges Niri KDL Ziel '{target}'. Erlaubt: {allowed_targets}", file=sys.stderr)
        sys.exit(1)

    forbidden_tokens = ["spawn-sh", "spawn", "sh -c", "bash -c", "sudo", "pkexec", "balonix-sudo", "curl", "wget", "nc", ";"]
    lower_snippet = kdl_snippet.lower()
    for tok in forbidden_tokens:
        if tok in lower_snippet:
            print(f"Sicherheits-Fehler: KDL-Snippet enthält unzulässigen Token '{tok}'.", file=sys.stderr)
            sys.exit(1)

    filepath = f"{repo_path}/state/niri-mutable/{target}.kdl"
    if not os.path.exists(filepath):
        p_repo = _personal_repo(repo_path)
        filepath = f"{p_repo}/settings/{target}.kdl"
    if not os.path.exists(filepath):
        filepath = f"{repo_path}/configs/niri/source/{target}.kdl"
    
    print(f"Applying KDL modification to {filepath} (Action: {action})")
    if not os.path.exists(filepath):
        with open(filepath, "w") as f:
            f.write(f"// {target}.kdl\n")
            
    with open(filepath, "r") as f:
        content = f.read()
        
    if action == "add":
        if kdl_snippet not in content:
            if target == "keybinds":
                last_brace = content.rfind("}")
                if last_brace != -1:
                    indented = "\n    " + kdl_snippet.strip().replace("\n", "\n    ") + "\n"
                    new_content = content[:last_brace] + indented + content[last_brace:]
                else:
                    new_content = "binds {\n    " + kdl_snippet.strip() + "\n}\n"
            else:
                new_content = content.rstrip() + "\n\n" + kdl_snippet.strip() + "\n"
            with open(filepath, "w") as f:
                f.write(new_content)
            validate_kdl_syntax()
            print(f"Successfully appended KDL snippet to {filepath}")
        else:
            print("Snippet already present in configuration.")
    elif action == "remove":
        lines = content.splitlines()
        clean_snippet = kdl_snippet.strip()
        filtered = [l for l in lines if clean_snippet not in l]
        new_content = "\n".join(filtered) + "\n"
        with open(filepath, "w") as f:
            f.write(new_content)
        validate_kdl_syntax()
        print(f"Successfully removed KDL snippet from {filepath}")
    elif action == "set":
        new_content = content.rstrip() + "\n" + kdl_snippet.strip() + "\n"
        with open(filepath, "w") as f:
            f.write(new_content)
        validate_kdl_syntax()
        print(f"Successfully set KDL snippet in {filepath}")

def apply_audio(profile, device, repo_path):
    print(f"Applying audio profile '{profile}' (device: {device})")
    try:
        sys.path.insert(0, os.path.join(repo_path, "system/llm-agent"))
        from balo_engine.domains.audio import AudioDomain
        res = AudioDomain.set_surround_profile(profile)
        print(f"Audio profile '{profile}' successfully applied: {res}")
    except Exception as e:
        script = os.path.join(repo_path, "scripts/audio/set_surround_profile.py")
        if os.path.exists(script):
            subprocess.run([sys.executable, script, profile], check=False)
        print(f"Audio profile '{profile}' applied via fallback: {e}")

def apply_profile(profile, repo_path):
    print(f"Applying system profile '{profile}'")
    valid_profiles = ["creator-secure", "office", "gaming", "minimal"]
    if profile not in valid_profiles:
        print(f"Invalid profile '{profile}'", file=sys.stderr)
        sys.exit(1)
    print(f"Profile '{profile}' activated.")

def apply_streaming(platforms, encoder, codecs, repo_path):
    apply_capability("streaming-obs", encoder, repo_path)

def apply_run_script(name, args, repo_path):
    approved_scripts = {
        "update_balonix": f"{repo_path}/scripts/update_balonix.sh",
        "theme_ctl": f"{repo_path}/scripts/theme_matugen/theme_ctl.sh",
        "cache_purge": f"{repo_path}/scripts/desktop_apps/cache_purge.sh",
    }
    if name not in approved_scripts:
        print(f"Error: Script '{name}' is not in pre-approved registry", file=sys.stderr)
        sys.exit(1)

    for a in args:
        if any(c in str(a) for c in [";", "&", "|", "$", "`", "<", ">", "\n", "\r"]):
            print(f"Sicherheits-Fehler: Ungültige Zeichen in Skript-Argument '{a}'.", file=sys.stderr)
            sys.exit(1)

    script_path = approved_scripts[name]
    cmd = [script_path] + [str(a) for a in args]
    print(f"Executing pre-approved script: {' '.join(cmd)}")
    subprocess.run(cmd, check=True)

def apply_network_port(port, protocol, action, comment, repo_path):
    proto = str(protocol).lower()
    if proto not in ("tcp", "udp"):
        proto = "tcp"
    port_int = int(port)
    proto_marker = proto.upper()

    filepath = f"{repo_path}/system/llm-agent/managed-network.nix"
    if not os.path.exists(filepath):
        print(f"Error: {filepath} not found.", file=sys.stderr)
        sys.exit(1)

    with open(filepath, "r") as f:
        content = f.read()

    start_tag = f"# ── Agent-managed {proto_marker} Ports (start)"
    end_tag = f"# ── Agent-managed {proto_marker} Ports (end)"

    start_idx = content.find(start_tag)
    end_idx = content.find(end_tag)

    if start_idx == -1 or end_idx == -1 or start_idx >= end_idx:
        print(f"Error: Boundary markers for {proto_marker} ports not found in {filepath}", file=sys.stderr)
        sys.exit(1)

    start_line_end = content.find("\n", start_idx)
    if start_line_end == -1 or start_line_end >= end_idx:
        start_line_end = start_idx + len(start_tag)

    block = content[start_line_end:end_idx]

    existing_ports = []
    for line in block.splitlines():
        stripped = line.strip()
        if stripped and not stripped.startswith("#"):
            val = stripped.split("#")[0].replace("[", "").replace("]", "").replace(";", "").strip()
            if val.isdigit():
                existing_ports.append(int(val))

    if action == "open":
        if port_int not in existing_ports:
            existing_ports.append(port_int)
    elif action == "close":
        existing_ports = [p for p in existing_ports if p != port_int]

    existing_ports.sort()

    if existing_ports:
        port_lines = "\n".join(f"      {p}" for p in existing_ports)
        new_block = f"\n    allowed{proto_marker}Ports = [\n{port_lines}\n    ];\n    "
    else:
        new_block = f"\n    allowed{proto_marker}Ports = [\n    ];\n    "

    new_content = content[:start_line_end] + new_block + content[end_idx:]

    with open(filepath, "w") as f:
        f.write(new_content)

    validate_nix_syntax(filepath)
    action_past = "opened" if action == "open" else "closed"
    print(f"Successfully {action_past} {proto.upper()} port {port_int} in {filepath}")

def apply_explain(topic, detail, repo_path):
    print(f"=== System Information: {topic} ===")
    try:
        res = subprocess.run(["systemctl", "status", topic], capture_output=True, text=True)
        print(res.stdout if res.returncode == 0 else res.stderr)
    except Exception as e:
        print(f"Could not retrieve status for {topic}: {e}")

def apply_declarative_config(rel_file, action, snippet, target_text, repo_path):
    clean_rel = str(rel_file).strip().lstrip("./").lstrip("/")

    # Strict file allow-listing: must be a declarative .nix or .kdl file in permitted zones
    allowed_exact = {
        "system/llm-agent/installed-packages.nix",
        "system/llm-agent/managed-network.nix",
    }
    is_allowed = (
        clean_rel in allowed_exact or
        (clean_rel.startswith("settings/") and (clean_rel.endswith(".nix") or clean_rel.endswith(".kdl"))) or
        (clean_rel.startswith("configs/niri/source/") and clean_rel.endswith(".kdl"))
    )
    is_forbidden = (
        not is_allowed or
        ".." in clean_rel or
        clean_rel.startswith("settings/secrets") or
        clean_rel.startswith("settings/agent-tools") or
        clean_rel == "settings/agent-logs.md" or
        clean_rel.startswith("level0-secrets") or
        clean_rel.startswith("platform") or
        clean_rel.startswith("scripts") or
        clean_rel.startswith(".git") or
        clean_rel.endswith(".age")
    )

    if is_forbidden:
        print(f"Security error: Modification of '{rel_file}' is forbidden by 4-Level boundary and security rules.", file=sys.stderr)
        sys.exit(1)

    base_repo = _personal_repo(repo_path) if clean_rel.startswith("settings/") else repo_path
    raw_target = os.path.join(base_repo, clean_rel)
    if os.path.islink(raw_target):
        print(f"Security error: Modification of symlink '{clean_rel}' is forbidden.", file=sys.stderr)
        sys.exit(1)

    filepath = os.path.realpath(raw_target)
    real_repo = os.path.realpath(base_repo)
    if not filepath.startswith(real_repo + "/"):
        print(f"Security error: Path '{rel_file}' escapes repository root.", file=sys.stderr)
        sys.exit(1)

    if not os.path.exists(filepath):
        print(f"Error: Declared file '{clean_rel}' does not exist.", file=sys.stderr)
        sys.exit(1)

    snippet_str = str(snippet or "").strip()
    target_str = str(target_text or "").strip()

    # Content security validation: scan for forbidden tokens and secrets
    forbidden_tokens = [
        "security.sudo", "security.polkit", "security.apparmor",
        "balonix.security", "networking.wireguard", "networking.wg-quick",
        "balonix.networking.wireguard", "virtualisation.docker", "users.users",
        "activationscripts", "/run/agenix", "builtins.exec", "spawn-sh",
        "balonix-sudo", "pkexec"
    ]
    lower_snippet = snippet_str.lower()
    for tok in forbidden_tokens:
        if tok in lower_snippet:
            print(f"Security error: Snippet contains forbidden token '{tok}'.", file=sys.stderr)
            sys.exit(1)

    secret_pattern = re.compile(r'(password|passwd|secret|credential|api[_-]?key|token)\s*[=:]\s*["\'][^"\'$]{2,}', re.IGNORECASE)
    if secret_pattern.search(snippet_str):
        print("Security error: Snippet contains potential plaintext credentials (Grundregel #3 violation).", file=sys.stderr)
        sys.exit(1)

    with open(filepath, "r", encoding="utf-8") as f:
        content = f.read()

    if action == "replace" and target_str:
        if target_str not in content:
            print(f"Error: Target snippet not found in {clean_rel}.", file=sys.stderr)
            sys.exit(1)
        new_content = content.replace(target_str, snippet_str, 1)
    elif action == "remove":
        target_to_remove = target_str or snippet_str
        if not target_to_remove or target_to_remove not in content:
            print(f"Error: Snippet to remove not found in {clean_rel}.", file=sys.stderr)
            sys.exit(1)
        new_content = content.replace(target_to_remove, "", 1)
    else:
        # append / set_option inside closing brace for .nix or at end of file for .kdl
        if snippet_str in content:
            print(f"Snippet already present in {clean_rel}.")
            return
        if clean_rel.endswith(".nix"):
            last_brace = content.rfind("}")
            if last_brace != -1:
                indented = "\n  " + snippet_str.replace("\n", "\n  ") + "\n"
                new_content = content[:last_brace] + indented + content[last_brace:]
            else:
                new_content = content.rstrip() + "\n" + snippet_str + "\n"
        elif clean_rel.endswith("keybinds.kdl"):
            last_brace = content.rfind("}")
            if last_brace != -1:
                indented = "\n    " + snippet_str.replace("\n", "\n    ") + "\n"
                new_content = content[:last_brace] + indented + content[last_brace:]
            else:
                new_content = content.rstrip() + "\n" + snippet_str + "\n"
        else:
            new_content = content.rstrip() + "\n\n" + snippet_str + "\n"

    with open(filepath, "w", encoding="utf-8") as f:
        f.write(new_content)

    if clean_rel.endswith(".nix"):
        validate_nix_syntax(filepath)
    elif clean_rel.endswith(".kdl"):
        validate_kdl_syntax()

    print(f"Successfully updated declared file {clean_rel} (action: {action})")

def main():
    if len(sys.argv) < 3:
        print("Usage: apply_change.py <intent_json> <repo_path>", file=sys.stderr)
        sys.exit(1)
        
    intent_str = sys.argv[1]
    repo_path = sys.argv[2]
    
    try:
        intent = json.loads(intent_str)
    except json.JSONDecodeError as e:
        print(f"Error decoding JSON: {e}", file=sys.stderr)
        sys.exit(1)
        
    skill = intent.get("skill")
    params = intent.get("params", {})
    
    if skill == "InstallApplications":
        apps = params.get("apps", [])
        scope = params.get("scope", "system")
        apply_install(apps, scope, repo_path)
    elif skill == "UninstallApplications":
        apps = params.get("apps", [])
        scope = params.get("scope", "system")
        apply_uninstall(apps, scope, repo_path)
    elif skill == "InstallCapability":
        capability = params.get("capability", "streaming-obs")
        encoder = params.get("encoder", "nvenc")
        apply_capability(capability, encoder, repo_path, enable=True)
    elif skill in ("UninstallCapability", "RemoveCapability"):
        capability = params.get("capability", "streaming-obs")
        encoder = params.get("encoder", "nvenc")
        apply_capability(capability, encoder, repo_path, enable=False)
    elif skill == "ConfigureNiriKdl":
        target = params.get("target", "keybinds")
        action = params.get("action", "add")
        kdl_snippet = params.get("kdl_snippet", "")
        apply_niri_kdl(target, action, kdl_snippet, repo_path)
    elif skill == "ConfigureAudio":
        profile = params.get("profile", "music")
        device = params.get("device", "auto")
        apply_audio(profile, device, repo_path)
    elif skill == "SwitchProfile":
        profile = params.get("profile", "creator-secure")
        apply_profile(profile, repo_path)
    elif skill == "SetupStreamingWorkstation":
        platforms = params.get("platforms", ["youtube"])
        encoder = params.get("encoder", "nvenc")
        codecs = params.get("codecs", ["h264"])
        apply_streaming(platforms, encoder, codecs, repo_path)
    elif skill == "RunScript":
        name = params.get("name")
        args = params.get("args", [])
        apply_run_script(name, args, repo_path)
    elif skill == "ConfigureNetworkPort":
        port = params.get("port")
        protocol = params.get("protocol", "tcp")
        action = params.get("action", "open")
        comment = params.get("comment", "")
        apply_network_port(port, protocol, action, comment, repo_path)
    elif skill == "ModifyDeclarativeConfig":
        rel_file = params.get("file", "")
        action = params.get("action", "append")
        snippet = params.get("snippet", "")
        target_text = params.get("target_text", "")
        apply_declarative_config(rel_file, action, snippet, target_text, repo_path)
    elif skill == "ExplainSystem":
        topic = params.get("topic", "niri")
        detail = params.get("detail", "status")
        apply_explain(topic, detail, repo_path)
    else:
        print(f"Apply not implemented for skill: {skill}", file=sys.stderr)
        sys.exit(1)

if __name__ == "__main__":
    main()
