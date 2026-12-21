#!/usr/bin/env python3
"""
BalonixOS — FOSS 3D Audio HRTF Profile Manager (PipeWire Native)
Supports pure OpenAL Soft & MIT KEMAR Public Domain / Open Source HRIR profiles.
Handles deterministic PipeWire stream routing via wpctl and systemd user service.
Acoustically validated spatial channel mapping (FL, FR, FC, LFE, RL, RR, SL, SR).
"""

import os
import sys
import subprocess
import time
import re
import struct

HRIR_REPO_DIR = os.path.expanduser("~/spatialwire/presets")
HRIR_FALLBACK_DIR = os.path.expanduser("~/.config/spatialwire/presets")
CONF_FILE = os.path.expanduser("~/.config/pipewire/filter-chain.conf")
VIRTUAL_SINK_NAME = "effect_input.virtual-surround-7.1-hesuvi"
VIRTUAL_PLAYBACK_NAME = "effect_output.virtual-surround-7.1-hesuvi"

FOSS_PROFILES = {
    "hear": "MIT KEMAR / Open Reference",
    "sadie_kemar": "SADIE II KEMAR HATS",
    "sadie_ku100": "SADIE II Neumann KU 100",
    "oal_dflt": "OpenAL Soft (Standard)",
    "oal+": "OpenAL Soft (Stark)",
    "oal++": "OpenAL Soft (Sehr stark)",
    "oal+++": "OpenAL Soft (Maximal)",
    "oal_cia0": "OpenAL Soft CIA Preset 0",
    "oal_cia1": "OpenAL Soft CIA Preset 1",
}


def run_cmd(cmd, check=False):
    try:
        res = subprocess.run(cmd, capture_output=True, text=True, check=check)
        return res.stdout.strip()
    except Exception:
        return ""


def get_wav_channels(wav_path):
    """Read WAV fmt chunk to determine whether it has 7 or 14 channels."""
    try:
        with open(wav_path, "rb") as f:
            data = f.read(128)
            idx = data.find(b"fmt ")
            if idx != -1:
                fmt_tag, nchan = struct.unpack("<HH", data[idx+8:idx+12])
                return nchan
    except Exception:
        pass
    return 14


def get_all_sinks_and_filters():
    """Extract all active sink & filter nodes and their IDs from wpctl status."""
    out = run_cmd(["wpctl", "status"])
    lines = out.splitlines()
    nodes = []
    current_section = None

    for line in lines:
        if "Sinks:" in line:
            current_section = "sinks"
            continue
        elif "Filters:" in line:
            current_section = "filters"
            continue
        elif any(k in line for k in ["Sources:", "Streams:", "Devices:", "Settings", "Video"]):
            current_section = None
            continue

        if current_section in ("sinks", "filters"):
            m = re.search(r"(\*?)\s*(\d+)\.\s+(.*)", line)
            if m:
                is_def = bool(m.group(1))
                nid = int(m.group(2))
                raw_label = m.group(3).strip()
                nodes.append({
                    "id": nid,
                    "label": raw_label,
                    "default": is_def,
                    "section": current_section
                })

    for s in nodes:
        info = run_cmd(["wpctl", "inspect", str(s["id"])])
        m_name = re.search(r'node\.name\s*=\s*"([^"]+)"', info)
        s["node_name"] = m_name.group(1) if m_name else ""

    return nodes


def get_hardware_sink(nodes=None):
    """Find the physical hardware audio sink (excluding virtual surround / null sinks)."""
    if nodes is None:
        nodes = get_all_sinks_and_filters()

    for s in nodes:
        name = s.get("node_name", "")
        label = s.get("label", "")
        if s.get("section") == "sinks":
            if "virtual-surround" not in name and "effect_" not in name and "mono_" not in name:
                if "Virtual Surround" not in label:
                    return s
    return None


def get_virtual_surround_sink(nodes=None):
    """Find the virtual surround input sink node if currently running."""
    if nodes is None:
        nodes = get_all_sinks_and_filters()

    for s in nodes:
        name = s.get("node_name", "")
        label = s.get("label", "")
        if (VIRTUAL_SINK_NAME in name or "Virtual Surround" in label) and "Output" not in label:
            return s
    return None


def generate_conf(wav_path, profile_name, hw_sink_name):
    nchan = get_wav_channels(wav_path)

    # 7-channel HeSuVi HRIR layout (e.g. hear.wav, oal_dflt.wav):
    # 0 = Front Left (FL -> Left Ear, ipsilateral)
    # 1 = Front Left (FL -> Right Ear, contralateral cross-talk)
    # 2 = Side Left  (SL -> Left Ear, ipsilateral)
    # 3 = Side Left  (SL -> Right Ear, contralateral cross-talk)
    # 4 = Rear Left  (RL -> Left Ear, ipsilateral)
    # 5 = Rear Left  (RL -> Right Ear, contralateral cross-talk)
    # 6 = Front Center & LFE (FC -> Symmetrical center)
    if nchan == 7:
        convolvers = f"""
                    # Front Left
                    {{ type = builtin label = convolver name = convFL_L  config = {{ filename = "{wav_path}" channel =  0 }} }}
                    {{ type = builtin label = convolver name = convFL_R  config = {{ filename = "{wav_path}" channel =  1 }} }}
                    # Side Left
                    {{ type = builtin label = convolver name = convSL_L  config = {{ filename = "{wav_path}" channel =  2 }} }}
                    {{ type = builtin label = convolver name = convSL_R  config = {{ filename = "{wav_path}" channel =  3 }} }}
                    # Rear Left
                    {{ type = builtin label = convolver name = convRL_L  config = {{ filename = "{wav_path}" channel =  4 }} }}
                    {{ type = builtin label = convolver name = convRL_R  config = {{ filename = "{wav_path}" channel =  5 }} }}
                    # Front Center (Symmetrical)
                    {{ type = builtin label = convolver name = convFC_L  config = {{ filename = "{wav_path}" channel =  6 }} }}
                    {{ type = builtin label = convolver name = convFC_R  config = {{ filename = "{wav_path}" channel =  6 }} }}
                    # Front Right (Mirrored from FL)
                    {{ type = builtin label = convolver name = convFR_L  config = {{ filename = "{wav_path}" channel =  1 }} }}
                    {{ type = builtin label = convolver name = convFR_R  config = {{ filename = "{wav_path}" channel =  0 }} }}
                    # Side Right (Mirrored from SL)
                    {{ type = builtin label = convolver name = convSR_L  config = {{ filename = "{wav_path}" channel =  3 }} }}
                    {{ type = builtin label = convolver name = convSR_R  config = {{ filename = "{wav_path}" channel =  2 }} }}
                    # Rear Right (Mirrored from RL)
                    {{ type = builtin label = convolver name = convRR_L  config = {{ filename = "{wav_path}" channel =  5 }} }}
                    {{ type = builtin label = convolver name = convRR_R  config = {{ filename = "{wav_path}" channel =  4 }} }}
                    # LFE / Subwoofer (Routed to Center HRIR)
                    {{ type = builtin label = convolver name = convLFE_L config = {{ filename = "{wav_path}" channel =  6 }} }}
                    {{ type = builtin label = convolver name = convLFE_R config = {{ filename = "{wav_path}" channel =  6 }} }}
        """
    else:
        # 14-channel HeSuVi HRIR layout (e.g. oal+.wav):
        # 0=FL_L, 1=FL_R, 2=SL_L, 3=SL_R, 4=RL_L, 5=RL_R, 6=FC_L
        # 7=FR_R, 8=FR_L, 9=SR_R, 10=SR_L, 11=RR_R, 12=RR_L, 13=FC_R
        convolvers = f"""
                    # Front Left
                    {{ type = builtin label = convolver name = convFL_L  config = {{ filename = "{wav_path}" channel =  0 }} }}
                    {{ type = builtin label = convolver name = convFL_R  config = {{ filename = "{wav_path}" channel =  1 }} }}
                    # Side Left
                    {{ type = builtin label = convolver name = convSL_L  config = {{ filename = "{wav_path}" channel =  2 }} }}
                    {{ type = builtin label = convolver name = convSL_R  config = {{ filename = "{wav_path}" channel =  3 }} }}
                    # Rear Left
                    {{ type = builtin label = convolver name = convRL_L  config = {{ filename = "{wav_path}" channel =  4 }} }}
                    {{ type = builtin label = convolver name = convRL_R  config = {{ filename = "{wav_path}" channel =  5 }} }}
                    # Front Center
                    {{ type = builtin label = convolver name = convFC_L  config = {{ filename = "{wav_path}" channel =  6 }} }}
                    {{ type = builtin label = convolver name = convFC_R  config = {{ filename = "{wav_path}" channel = 13 }} }}
                    # Front Right
                    {{ type = builtin label = convolver name = convFR_L  config = {{ filename = "{wav_path}" channel =  8 }} }}
                    {{ type = builtin label = convolver name = convFR_R  config = {{ filename = "{wav_path}" channel =  7 }} }}
                    # Side Right
                    {{ type = builtin label = convolver name = convSR_L  config = {{ filename = "{wav_path}" channel = 10 }} }}
                    {{ type = builtin label = convolver name = convSR_R  config = {{ filename = "{wav_path}" channel =  9 }} }}
                    # Rear Right
                    {{ type = builtin label = convolver name = convRR_L  config = {{ filename = "{wav_path}" channel = 12 }} }}
                    {{ type = builtin label = convolver name = convRR_R  config = {{ filename = "{wav_path}" channel = 11 }} }}
                    # LFE / Subwoofer (Treated as FC)
                    {{ type = builtin label = convolver name = convLFE_L config = {{ filename = "{wav_path}" channel =  6 }} }}
                    {{ type = builtin label = convolver name = convLFE_R config = {{ filename = "{wav_path}" channel = 13 }} }}
        """

    return f"""# BalonixOS — PipeWire Virtual Surround (FOSS 3D HRTF Filter-Chain)
# Profil: {profile_name} ({nchan}-Kanal HRIR)
# Physical Target: {hw_sink_name}

context.properties = {{ log.level = 0 }}

context.spa-libs = {{
    audio.convert.* = audioconvert/libspa-audioconvert
    support.*       = support/libspa-support
}}

context.modules = [
    {{ name = libpipewire-module-rt
        flags = [ ifexists nofail ]
        args = {{
            nice.level   = -11
            rt.prio      = 88
            rt.time.soft = 2000000
            rt.time.hard = 2000000
        }}
    }}
    {{ name = libpipewire-module-protocol-native }}
    {{ name = libpipewire-module-client-node }}
    {{ name = libpipewire-module-adapter }}
    {{ name = libpipewire-module-filter-chain
        flags = [ nofail ]
        args = {{
            node.description = "Virtual Surround 7.1 ({profile_name})"
            media.name       = "Virtual Surround 7.1 ({profile_name})"
            filter.graph = {{
                nodes = [
                    # Input duplicates for 7.1 positions
                    {{ type = builtin label = copy name = copyFL  }}
                    {{ type = builtin label = copy name = copyFR  }}
                    {{ type = builtin label = copy name = copyFC  }}
                    {{ type = builtin label = copy name = copyLFE }}
                    {{ type = builtin label = copy name = copyRL  }}
                    {{ type = builtin label = copy name = copyRR  }}
                    {{ type = builtin label = copy name = copySL  }}
                    {{ type = builtin label = copy name = copySR  }}

                    # Convolver nodes
{convolvers}

                    # Stereo binaural mixers (Left and Right Ear)
                    {{ type = builtin label = mixer name = mixL }}
                    {{ type = builtin label = mixer name = mixR }}
                ]
                links = [
                    # Input routing to convolvers
                    {{ output = "copyFL:Out"  input = "convFL_L:In"  }}
                    {{ output = "copyFL:Out"  input = "convFL_R:In"  }}
                    {{ output = "copySL:Out"  input = "convSL_L:In"  }}
                    {{ output = "copySL:Out"  input = "convSL_R:In"  }}
                    {{ output = "copyRL:Out"  input = "convRL_L:In"  }}
                    {{ output = "copyRL:Out"  input = "convRL_R:In"  }}
                    {{ output = "copyFC:Out"  input = "convFC_L:In"  }}
                    {{ output = "copyFC:Out"  input = "convFC_R:In"  }}
                    {{ output = "copyFR:Out"  input = "convFR_L:In"  }}
                    {{ output = "copyFR:Out"  input = "convFR_R:In"  }}
                    {{ output = "copySR:Out"  input = "convSR_L:In"  }}
                    {{ output = "copySR:Out"  input = "convSR_R:In"  }}
                    {{ output = "copyRR:Out"  input = "convRR_L:In"  }}
                    {{ output = "copyRR:Out"  input = "convRR_R:In"  }}
                    {{ output = "copyLFE:Out" input = "convLFE_L:In" }}
                    {{ output = "copyLFE:Out" input = "convLFE_R:In" }}

                    # Mixer inputs for Left Ear (mixL)
                    {{ output = "convFL_L:Out"  input = "mixL:In 1" }}
                    {{ output = "convSL_L:Out"  input = "mixL:In 2" }}
                    {{ output = "convRL_L:Out"  input = "mixL:In 3" }}
                    {{ output = "convFC_L:Out"  input = "mixL:In 4" }}
                    {{ output = "convFR_L:Out"  input = "mixL:In 5" }}
                    {{ output = "convSR_L:Out"  input = "mixL:In 6" }}
                    {{ output = "convRR_L:Out"  input = "mixL:In 7" }}
                    {{ output = "convLFE_L:Out" input = "mixL:In 8" }}

                    # Mixer inputs for Right Ear (mixR)
                    {{ output = "convFL_R:Out"  input = "mixR:In 1" }}
                    {{ output = "convSL_R:Out"  input = "mixR:In 2" }}
                    {{ output = "convRL_R:Out"  input = "mixR:In 3" }}
                    {{ output = "convFC_R:Out"  input = "mixR:In 4" }}
                    {{ output = "convFR_R:Out"  input = "mixR:In 5" }}
                    {{ output = "convSR_R:Out"  input = "mixR:In 6" }}
                    {{ output = "convRR_R:Out"  input = "mixR:In 7" }}
                    {{ output = "convLFE_R:Out" input = "mixR:In 8" }}
                ]
                inputs  = [ "copyFL:In" "copyFR:In" "copyFC:In" "copyLFE:In" "copyRL:In" "copyRR:In" "copySL:In" "copySR:In" ]
                outputs = [ "mixL:Out" "mixR:Out" ]
            }}
            capture.props = {{
                node.name      = "{VIRTUAL_SINK_NAME}"
                media.class    = Audio/Sink
                audio.channels = 8
                audio.position = [ FL FR FC LFE RL RR SL SR ]
            }}
            playback.props = {{
                node.name      = "{VIRTUAL_PLAYBACK_NAME}"
                node.passive   = true
                audio.channels = 2
                audio.position = [ FL FR ]
                target.object  = "{hw_sink_name}"
            }}
        }}
    }}
]
"""


def cleanup_duplicate_links(hw_sink_name):
    """Disconnect direct application streams from hardware sink when virtual surround is active."""
    out = run_cmd(["pw-link", "-l"])
    lines = out.splitlines()

    current_port = None
    for line in lines:
        if ":" in line and not line.startswith(" ") and not line.startswith("|"):
            current_port = line.strip()
        elif "|<-" in line or "|->" in line:
            if not current_port:
                continue
            target_port = line.split(">", 1)[-1].split("<", 1)[-1].strip()
            if hw_sink_name in current_port:
                if VIRTUAL_PLAYBACK_NAME not in target_port and "effect_output" not in target_port and "clickclick" not in target_port:
                    run_cmd(["pw-link", "-d", target_port, current_port])
            elif hw_sink_name in target_port:
                if VIRTUAL_PLAYBACK_NAME not in current_port and "effect_output" not in current_port and "clickclick" not in current_port:
                    run_cmd(["pw-link", "-d", current_port, target_port])


def set_profile(target, label=None):
    if not target or target in ("none", "Stereo", "disable", "stop"):
        disable_profile()
        return

    # If target is a path like "/path/to/hear.wav", extract key
    clean_key = os.path.splitext(os.path.basename(target))[0]

    # Resolve WAV path
    wav_path = None
    if os.path.isfile(target):
        wav_path = os.path.abspath(target)
    else:
        candidates = [
            os.path.join(HRIR_REPO_DIR, f"{clean_key}.wav"),
            os.path.join(HRIR_FALLBACK_DIR, f"{clean_key}.wav"),
            os.path.join(HRIR_REPO_DIR, f"{target}.wav"),
            os.path.join(HRIR_FALLBACK_DIR, f"{target}.wav"),
        ]
        for c in candidates:
            if os.path.isfile(c):
                wav_path = c
                break

    if not wav_path or not os.path.isfile(wav_path):
        print(f"Fehler: HRIR-Profildatei '{target}' nicht gefunden in {HRIR_REPO_DIR} oder {HRIR_FALLBACK_DIR}")
        sys.exit(1)

    profile_display = label or FOSS_PROFILES.get(clean_key, clean_key)

    # Detect hardware sink
    hw_sink = get_hardware_sink()
    if not hw_sink:
        print("Fehler: Kein physischer Hardware-Audio-Sink gefunden.")
        sys.exit(1)

    hw_sink_name = hw_sink.get("node_name", "")
    if not hw_sink_name:
        info = run_cmd(["wpctl", "inspect", str(hw_sink["id"])])
        m = re.search(r'node\.name\s*=\s*"([^"]+)"', info)
        hw_sink_name = m.group(1) if m else hw_sink.get("label", "Default_Audio_Sink")

    # Generate and write new configuration
    os.makedirs(os.path.dirname(CONF_FILE), exist_ok=True)
    conf_content = generate_conf(wav_path, profile_display, hw_sink_name)
    with open(CONF_FILE, "w") as f:
        f.write(conf_content)

    # Restart pipewire-filter-chain service
    subprocess.run(["systemctl", "--user", "restart", "pipewire-filter-chain.service"], capture_output=True)

    # Wait for virtual surround sink to register
    vsink = None
    for _ in range(25):
        time.sleep(0.1)
        vsink = get_virtual_surround_sink()
        if vsink:
            break

    if vsink:
        vsink_id = vsink["id"]
        # Set as default sink in WirePlumber
        run_cmd(["wpctl", "set-default", str(vsink_id)])
        time.sleep(0.2)

        # Connect playback to hardware sink if not already linked
        run_cmd(["pw-link", f"{VIRTUAL_PLAYBACK_NAME}:output_FL", f"{hw_sink_name}:playback_FL"])
        run_cmd(["pw-link", f"{VIRTUAL_PLAYBACK_NAME}:output_FR", f"{hw_sink_name}:playback_FR"])

        # Prevent double routing
        cleanup_duplicate_links(hw_sink_name)

        # Notify clickclick if running to re-anchor stream smoothly
        run_cmd(["pkill", "-USR1", "-x", "clickclick_rs"])

        run_cmd(["notify-send", "-i", "audio-headphones", "3D Audio & HRTF (FOSS)", f"Aktiviert: {profile_display}"])
        print(f"✓ Virtual Surround 7.1 aktiviert ({profile_display}) an {hw_sink_name} (Node ID {vsink_id})")
    else:
        print("Fehler: Virtual Surround Sink konnte nicht in PipeWire registriert werden.")
        sys.exit(1)


def disable_profile():
    subprocess.run(["systemctl", "--user", "stop", "pipewire-filter-chain.service"], capture_output=True)
    if os.path.exists(CONF_FILE):
        try:
            os.remove(CONF_FILE)
        except Exception:
            pass

    hw_sink = get_hardware_sink()
    run_cmd(["pkill", "-USR1", "-x", "clickclick_rs"])
    if hw_sink:
        run_cmd(["wpctl", "set-default", str(hw_sink["id"])])
        run_cmd(["notify-send", "-i", "audio-headphones", "Surround Sound", "Deaktiviert → Direkt auf Soundkarte"])
        print(f"✓ Virtual Surround deaktiviert. Standard-Ausgabe auf {hw_sink.get('label')} wiederhergestellt.")
    else:
        print("✓ Virtual Surround deaktiviert.")


def list_profiles():
    import json
    profiles = [{"id": "Stereo", "label": "Stereo (Surround deaktiviert)"}]
    for pid, label in FOSS_PROFILES.items():
        wav_path = os.path.join(HRIR_REPO_DIR, f"{pid}.wav")
        if not os.path.isfile(wav_path):
            wav_path = os.path.join(HRIR_FALLBACK_DIR, f"{pid}.wav")
        if os.path.isfile(wav_path):
            profiles.append({"id": pid, "label": label})
    print(json.dumps(profiles, indent=2))


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Verwendung: set_surround_profile.py [set <profile_id_or_path> [label] | disable | list]")
        sys.exit(1)

    action = sys.argv[1]
    if action == "set" and len(sys.argv) > 2:
        lbl = sys.argv[3] if len(sys.argv) > 3 else None
        set_profile(sys.argv[2], lbl)
    elif action in ("disable", "stop", "none", "Stereo"):
        disable_profile()
    elif action in ("list", "profiles"):
        list_profiles()
    else:
        print(f"Unbekannter Befehl: {action}")
        sys.exit(1)
