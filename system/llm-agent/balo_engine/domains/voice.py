"""
BalonixOS Voice Domain
Text-to-Speech (TTS), Speech-to-Text (STT) and native PipeWire audio recording.
Supports Piper, Kokoro, and Speech-Dispatcher with SecretShield protection.
"""

import os
import sys
import json
import shutil
import subprocess
from typing import Dict, Any, Optional

from balo_engine.config import RUNTIME_DIR, SENSITIVE_APP_IDS


class VoiceDomain:
    """Manages audio capture, speech synthesis, and transcription in BalonixOS."""

    VOICE_DIR = os.path.join(RUNTIME_DIR, "voice")

    @classmethod
    def _ensure_dir(cls) -> str:
        os.makedirs(cls.VOICE_DIR, mode=0o700, exist_ok=True)
        return cls.VOICE_DIR

    @classmethod
    def get_status(cls) -> Dict[str, Any]:
        """Detects available TTS/STT binaries and models on the host."""
        balonix_voice = shutil.which("balonix-voice")
        piper_bin = shutil.which("piper") or shutil.which("piper-tts")
        espeak_bin = shutil.which("espeak-ng")
        spd_say = shutil.which("spd-say")
        mpv_bin = shutil.which("mpv")
        pw_record = shutil.which("pw-record")
        pw_play = shutil.which("pw-play")

        available_engines = []
        if balonix_voice:
            available_engines.append("balonix-voice")
        if piper_bin:
            available_engines.append("piper")
        if espeak_bin:
            available_engines.append("espeak-ng")
        if spd_say:
            available_engines.append("spd-say")

        return {
            "available_tts": available_engines,
            "default_tts": available_engines[0] if available_engines else "none",
            "can_record": bool(pw_record or shutil.which("ffmpeg")),
            "can_play": bool(pw_play or mpv_bin),
            "pw_record": bool(pw_record),
            "spd_say": bool(spd_say),
            "piper": bool(piper_bin),
            "espeak_ng": bool(espeak_bin),
            "balonix_voice": bool(balonix_voice),
        }

    @classmethod
    def speak(
        cls,
        text: str,
        engine: str = "auto",
        speed: float = 1.0,
    ) -> Dict[str, Any]:
        """
        Synthesizes and speaks text out loud.
        Prefers Rust `balonix-voice` (Piper TTS + SecretShield) and never forces
        robotic `spd-say` when Piper or `espeak-ng` is selected/available.
        """
        if not text or not text.strip():
            return {"success": False, "error": "Kein Text zum Sprechen übergeben."}

        # Level 0 Security: SecretShield pre-check
        lower_text = text.lower()
        forbidden_tokens = [
            "bearer ", "ssh-rsa", "ssh-ed25519", "private key",
            "password", "passwort", "secret", "token", "age1", "api_key",
        ]
        if any(kw in lower_text for kw in forbidden_tokens):
            return {
                "success": False,
                "error": "SecretShield aktiv: Das laute Vorlesen von API-Keys/Passwörtern ist blockiert.",
                "security_block": True,
            }

        status = cls.get_status()
        available = status.get("available_tts", [])

        if not available:
            return {
                "success": False,
                "error": "Keine TTS-Engine auf dem System gefunden (weder piper, espeak-ng noch spd-say).",
            }

        selected_engine = engine if engine != "auto" else status.get("default_tts")

        try:
            if selected_engine == "balonix-voice" and status.get("balonix_voice"):
                cmd = ["balonix-voice", "speak", "--speed", f"{float(speed):.2f}", text]
                subprocess.run(cmd, check=True, timeout=60)
                return {
                    "success": True,
                    "engine": "balonix-voice",
                    "text": text[:100] + ("..." if len(text) > 100 else ""),
                }
            if selected_engine == "piper":
                piper_bin = shutil.which("piper") or shutil.which("piper-tts")
                if not piper_bin:
                    return {"success": False, "error": "piper binary nicht gefunden."}
                cls._ensure_dir()
                out_wav = os.path.join(cls.VOICE_DIR, "tts_out.wav")
                subprocess.run(
                    [piper_bin, "--output_file", out_wav],
                    input=text.encode("utf-8"),
                    check=True,
                    timeout=20,
                )
                if shutil.which("pw-play"):
                    subprocess.run(["pw-play", out_wav], check=True, timeout=30)
                return {"success": True, "engine": "piper"}
            if selected_engine == "espeak-ng":
                subprocess.run(["espeak-ng", "-v", "de", "--", text], check=True, timeout=20)
                return {"success": True, "engine": "espeak-ng"}
            if selected_engine == "spd-say":
                rate = max(-100, min(100, int((speed - 1.0) * 100)))
                subprocess.run(["spd-say", "-r", str(rate), "--", text], check=True, timeout=15)
                return {
                    "success": True,
                    "engine": "spd-say",
                    "text": text[:100] + ("..." if len(text) > 100 else ""),
                }
            return {
                "success": False,
                "error": f"Gewählte Engine '{selected_engine}' ist nicht konfiguriert.",
            }
        except Exception as e:
            return {"success": False, "error": str(e)}

    @classmethod
    def record(
        cls,
        duration_s: float = 3.0,
        filename: Optional[str] = None,
    ) -> Dict[str, Any]:
        """
        Records microphone input via native PipeWire pw-record.
        Saves uncompressed 48kHz WAV into private tmpfs directory.
        """
        cls._ensure_dir()
        duration_s = max(0.5, min(60.0, float(duration_s)))
        if filename:
            safe_name = os.path.basename(filename)
            if not safe_name.endswith(".wav"):
                safe_name += ".wav"
        else:
            safe_name = f"mic_{int(duration_s)}s.wav"
        out_wav = os.path.join(cls.VOICE_DIR, safe_name)

        pw_record = shutil.which("pw-record")
        if not pw_record:
            return {"success": False, "error": "pw-record nicht verfügbar."}

        try:
            # Native pipewire capture with timeout - no shell=True
            cmd = ["timeout", str(duration_s), pw_record, out_wav]
            subprocess.run(cmd, capture_output=True, timeout=duration_s + 5)

            if os.path.exists(out_wav) and os.path.getsize(out_wav) > 100:
                return {
                    "success": True,
                    "path": out_wav,
                    "duration_s": duration_s,
                    "size_bytes": os.path.getsize(out_wav),
                }
            return {"success": False, "error": "Aufnahme erzeugte keine gültige Audiodatei."}
        except Exception as e:
            return {"success": False, "error": str(e)}
