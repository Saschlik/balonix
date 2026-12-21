#!/usr/bin/env python3
"""
BalonixOS Whisper Dictation & STT Engine
----------------------------------------
Local, high-speed, 100% offline speech-to-text powered by whisper-cpp (MIT).
Supports:
  1. Hold-to-Talk Global Dictation (`AltGr + Space`) via Wayland `wtype` injection.
  2. Pill-assisted Voice Assistant recording & transcription for AGS4 / Astal.
  3. Model auto-discovery & verification (~/.local/share/balonix/models/ggml-base.bin).
"""

import sys
import os
import glob
import time
import json
import struct
import select
import shutil
import signal
import subprocess
from pathlib import Path

# Paths & Files — strictly private per-user runtime directory (never `/dev/shm`)
HOME = os.path.expanduser("~")
MODELS_DIR = os.path.join(HOME, ".local/share/balonix/models")
RUNTIME_BASE = os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}"
VOICE_RUNTIME_DIR = os.path.join(RUNTIME_BASE, "balonix", "voice")
os.makedirs(os.path.dirname(VOICE_RUNTIME_DIR), mode=0o700, exist_ok=True)
os.makedirs(VOICE_RUNTIME_DIR, mode=0o700, exist_ok=True)
try:
    os.chmod(VOICE_RUNTIME_DIR, 0o700)
except OSError:
    pass

CONFIG_FILE = next(
    (
        p
        for p in (
            os.path.join(HOME, ".config/balonix/ai_persona.json"),
            os.path.join(HOME, "balonixOS/settings/ai_persona.json"),
        )
        if os.path.exists(p)
    ),
    os.path.join(HOME, ".config/balonix/ai_persona.json"),
)

PILL_WAV = os.path.join(VOICE_RUNTIME_DIR, "pill.wav")
PILL_PID_FILE = os.path.join(VOICE_RUNTIME_DIR, "pill.pid")
DICTATE_WAV = os.path.join(VOICE_RUNTIME_DIR, "dictate.wav")
DICTATE_PID_FILE = os.path.join(VOICE_RUNTIME_DIR, "dictate.pid")

# Key Codes (Linux Input Event EV_KEY)
EV_KEY = 1
KEY_SPACE = 57
KEY_RIGHTALT = 100
KEY_LEFTALT = 56
KEY_HANGEUL = 122


def get_stt_config() -> dict:
    """Reads STT configuration from ai_persona.json."""
    default_cfg = {
        "enabled": True,
        "model": "base",
        "language": "auto",
    }
    if os.path.exists(CONFIG_FILE):
        try:
            with open(CONFIG_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                return data.get("stt", default_cfg)
        except Exception:
            pass
    return default_cfg


def find_whisper_cli() -> str:
    """Locates the whisper-cli binary in PATH, system profiles or nix store."""
    found = shutil.which("whisper-cli")
    if found and os.path.exists(found):
        return found

    candidates = [
        "/run/current-system/sw/bin/whisper-cli",
        f"{HOME}/.nix-profile/bin/whisper-cli",
    ]
    user_env = os.environ.get("USER")
    if user_env:
        candidates.append(f"/etc/profiles/per-user/{user_env}/bin/whisper-cli")
    for c in candidates:
        if os.path.exists(c) and os.access(c, os.X_OK):
            return c

    # Search nix store fallback
    store_matches = glob.glob("/nix/store/*whisper-cpp*/bin/whisper-cli")
    if store_matches:
        return sorted(store_matches)[-1]

    return "whisper-cli"


def find_wtype() -> str:
    """Locates the wtype binary for Wayland text injection."""
    found = shutil.which("wtype")
    if found:
        return found
    candidates = [
        "/run/current-system/sw/bin/wtype",
        f"{HOME}/.nix-profile/bin/wtype",
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    store_matches = glob.glob("/nix/store/*wtype*/bin/wtype")
    if store_matches:
        return sorted(store_matches)[-1]
    return "wtype"


def ensure_model_path(model_name: str) -> str:
    """Ensures the requested GGML Whisper model exists, downloading if necessary."""
    os.makedirs(MODELS_DIR, exist_ok=True)
    clean_name = model_name.strip()
    if clean_name.startswith("whisper-"):
        clean_name = clean_name.replace("whisper-", "")
    if not clean_name.startswith("ggml-"):
        model_filename = f"ggml-{clean_name}.bin"
    else:
        model_filename = f"{clean_name}.bin"

    model_path = os.path.join(MODELS_DIR, model_filename)
    if os.path.exists(model_path) and os.path.getsize(model_path) > 1024 * 1024:
        return model_path

    # Auto-download from official whisper.cpp HuggingFace repo
    url = f"https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{model_filename}"
    notify("Balo STT", f"Lade {model_filename} herunter (~140 MB)...", timeout=10000)
    try:
        subprocess.run(["curl", "-L", "-o", model_path, url], check=True, timeout=120)
        return model_path
    except Exception as e:
        sys.stderr.write(f"Model download failed: {e}\n")
        # Fallback to base model if tiny failed, or vice versa
        base_path = os.path.join(MODELS_DIR, "ggml-base.bin")
        if os.path.exists(base_path):
            return base_path
        return model_path


def notify(title: str, message: str, timeout: int = 3000, urgency: str = "normal"):
    """Emits an in-place desktop notification via notify-send."""
    cmd = [
        "notify-send",
        "-t", str(timeout),
        "-u", urgency,
        "-h", "string:x-canonical-private-synchronous:balonix-stt",
        "-a", "Balo STT",
        title,
        message,
    ]
    try:
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except Exception:
        pass


def play_cue(sound_name: str):
    """Plays an audio cue in background without blocking."""
    try:
        subprocess.Popen(
            ["canberra-gtk-play", "-i", sound_name],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    except Exception:
        pass


def transcribe_wav(wav_path: str, model_name: str = "base", lang: str = "auto") -> str:
    """Runs whisper-cli on the WAV file and returns clean transcribed text."""
    if not os.path.exists(wav_path) or os.path.getsize(wav_path) < 1000:
        return ""

    whisper_bin = find_whisper_cli()
    model_file = ensure_model_path(model_name)

    cmd = [
        whisper_bin,
        "-m", model_file,
        "-f", wav_path,
        "-np",          # No verbose prints
        "-nt",          # No timestamps
        "-t", "4",      # 4 CPU threads
    ]
    # whisper-cli defaults to [en] if -l is omitted.
    # We MUST pass -l explicitly so German and English are both recognized properly.
    effective_lang = (lang or "auto").strip().lower()
    if effective_lang in ("auto", "de", "en"):
        cmd.extend(["-l", effective_lang])
    else:
        cmd.extend(["-l", "auto"])

    # Anchor prompt so auto-detect is guided towards German / English
    if effective_lang == "auto":
        cmd.extend(["--prompt", "Hallo, das ist ein Gespräch auf Deutsch oder Englisch."])

    try:
        res = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=15)
        raw_text = res.stdout.strip()
    except Exception as e:
        sys.stderr.write(f"Whisper inference error: {e}\n")
        return ""

    # Clean text: remove bracketed audio descriptions like [Musik], *Bedrohliche Musik*
    lines = []
    for line in raw_text.splitlines():
        line = line.strip()
        # Filter pure hallucinations or sound indicators
        if line.startswith("*") and line.endswith("*"):
            continue
        if line.startswith("[") and line.endswith("]"):
            continue
        if line.startswith("(") and line.endswith(")"):
            continue
        lines.append(line)

    clean_text = " ".join(lines).strip()
    return clean_text


def wait_for_key_release(timeout_sec: float = 30.0) -> bool:
    """
    Listens to /dev/input/event* devices for release of Space or AltGr.
    Returns True when a release occurs or on timeout.
    """
    event_fds = []
    for p in glob.glob("/dev/input/event*"):
        try:
            fd = os.open(p, os.O_RDONLY | os.O_NONBLOCK)
            event_fds.append(fd)
        except Exception:
            pass

    if not event_fds:
        time.sleep(1.5)
        return True

    fmt = "qqHHi" if struct.calcsize("q") == 8 else "llHHi"
    event_size = struct.calcsize(fmt)
    start_time = time.time()
    min_hold_time = 0.35  # Require minimum hold so instant tap doesn't abort prematurely

    try:
        while time.time() - start_time < timeout_sec:
            r, _, _ = select.select(event_fds, [], [], 0.05)
            for fd in r:
                try:
                    data = os.read(fd, event_size * 16)
                    while len(data) >= event_size:
                        sec, usec, ev_type, code, value = struct.unpack(fmt, data[:event_size])
                        data = data[event_size:]
                        # EV_KEY = 1, value == 0 means key release (up)
                        if ev_type == EV_KEY and value == 0:
                            if code in (KEY_SPACE, KEY_RIGHTALT, KEY_LEFTALT, KEY_HANGEUL):
                                if time.time() - start_time >= min_hold_time:
                                    return True
                except Exception:
                    pass
    finally:
        for fd in event_fds:
            try:
                os.close(fd)
            except Exception:
                pass

    return True


def run_dictation():
    """Global dictation mode: Hold AltGr + Space -> record -> transcribe -> wtype inject."""
    cfg = get_stt_config()
    if not cfg.get("enabled", True):
        notify("Balo Diktat", "Spracheingabe ist in den Einstellungen deaktiviert.")
        return

    # Check if a dictation is already recording (toggle safeguard)
    if os.path.exists(DICTATE_PID_FILE):
        try:
            with open(DICTATE_PID_FILE, "r") as f:
                old_pid = int(f.read().strip())
            os.kill(old_pid, signal.SIGTERM)
            os.remove(DICTATE_PID_FILE)
            notify("Balo Diktat", "Aufnahme abgebrochen.")
            return
        except Exception:
            try:
                os.remove(DICTATE_PID_FILE)
            except Exception:
                pass

    # Start pw-record
    play_cue("message-new-instant")
    notify("🎙 Diktat aktiv", "AltGr + Leertaste loslassen zum Einfügen…", timeout=20000)

    try:
        if os.path.exists(DICTATE_WAV):
            os.remove(DICTATE_WAV)
    except Exception:
        pass

    rec_proc = subprocess.Popen(
        ["pw-record", "--rate", "16000", "--channels", "1", DICTATE_WAV],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    with open(DICTATE_PID_FILE, "w") as f:
        f.write(str(rec_proc.pid))

    try:
        # Wait until user releases the key combination
        wait_for_key_release(timeout_sec=30.0)
    finally:
        # Stop recording process cleanly
        try:
            rec_proc.terminate()
            rec_proc.wait(timeout=1.5)
        except Exception:
            rec_proc.kill()
        try:
            if os.path.exists(DICTATE_PID_FILE):
                os.remove(DICTATE_PID_FILE)
        except Exception:
            pass

    notify("⏳ Transkribiere…", "Whisper verarbeitet Audio…", timeout=5000)
    model = cfg.get("model", "base")
    lang = cfg.get("language", "auto")

    text = transcribe_wav(DICTATE_WAV, model_name=model, lang=lang)

    # Clean up WAV file from shm
    try:
        if os.path.exists(DICTATE_WAV):
            os.remove(DICTATE_WAV)
    except Exception:
        pass

    if text:
        play_cue("complete")
        notify("✓ Eingefügt", text, timeout=3000)
        # Inject text into active focused Wayland window
        wtype_bin = find_wtype()
        try:
            # Add a trailing space so consecutive dictations flow naturally
            subprocess.run([wtype_bin, "--", text + " "], timeout=3.0)
        except Exception as e:
            sys.stderr.write(f"wtype injection failed: {e}\n")
            # Fallback to wl-copy
            subprocess.run(["wl-copy", text])
    else:
        notify("— Keine Sprache", "Es wurde kein Text erkannt.", timeout=2000)


def start_pill_recording() -> bool:
    """Starts background audio recording for the Pill microphone."""
    if os.path.exists(PILL_PID_FILE):
        return True  # Already recording

    try:
        if os.path.exists(PILL_WAV):
            os.remove(PILL_WAV)
    except Exception:
        pass

    proc = subprocess.Popen(
        ["pw-record", "--rate", "16000", "--channels", "1", PILL_WAV],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    with open(PILL_PID_FILE, "w") as f:
        f.write(str(proc.pid))
    play_cue("message-new-instant")
    return True


def stop_pill_recording_and_transcribe() -> dict:
    """Stops the Pill recording, transcribes, and returns JSON."""
    if os.path.exists(PILL_PID_FILE):
        try:
            with open(PILL_PID_FILE, "r") as f:
                pid = int(f.read().strip())
            os.kill(pid, signal.SIGTERM)
        except Exception:
            pass
        try:
            os.remove(PILL_PID_FILE)
        except Exception:
            pass

    time.sleep(0.2)  # Allow buffer flush
    cfg = get_stt_config()
    model = cfg.get("model", "base")
    lang = cfg.get("language", "auto")

    text = transcribe_wav(PILL_WAV, model_name=model, lang=lang)

    try:
        if os.path.exists(PILL_WAV):
            os.remove(PILL_WAV)
    except Exception:
        pass

    if text:
        play_cue("complete")

    return {"status": "ok", "text": text}


def _delegate_to_balonix_voice(sub_args: list[str]) -> bool:
    """Delegates to the hardened Rust `balonix-voice` command if installed."""
    voice_bin = shutil.which("balonix-voice")
    if voice_bin:
        res = subprocess.run([voice_bin, *sub_args])
        sys.exit(res.returncode)
    orch_bin = shutil.which("balonixos-orchestrator")
    if orch_bin:
        res = subprocess.run([orch_bin, "voice", *sub_args])
        sys.exit(res.returncode)
    return False


def main():
    if len(sys.argv) < 2 or sys.argv[1] == "--dictate":
        _delegate_to_balonix_voice(["dictate"])
        run_dictation()
    elif sys.argv[1] == "--start-record":
        _delegate_to_balonix_voice(["pill-start"])
        start_pill_recording()
        print(json.dumps({"status": "recording"}))
    elif sys.argv[1] == "--stop-and-transcribe":
        _delegate_to_balonix_voice(["pill-stop"])
        result = stop_pill_recording_and_transcribe()
        print(json.dumps(result))
    elif sys.argv[1] == "--is-recording":
        is_rec = os.path.exists(PILL_PID_FILE)
        print(json.dumps({"recording": is_rec}))
    elif sys.argv[1] == "--transcribe-file" and len(sys.argv) >= 3:
        target_wav = sys.argv[2]
        cfg = get_stt_config()
        text = transcribe_wav(target_wav, model_name=cfg.get("model", "base"), lang=cfg.get("language", "auto"))
        print(text)
    else:
        print(f"Usage: {sys.argv[0]} [--dictate | --start-record | --stop-and-transcribe | --is-recording | --transcribe-file <path>]")


if __name__ == "__main__":
    main()
