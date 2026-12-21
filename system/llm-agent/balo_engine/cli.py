"""
CLI Entry Point for Balonix Agentic Desktop Engine (`balo-engine`)
"""

import os
import sys
import json
import argparse
import subprocess
from typing import List, Optional

from balo_engine import __version__
from balo_engine.context import ContextEngine
from balo_engine.actions import ActionEngine
from balo_engine.mcp_hub import MCPHub
from balo_engine.router import LLMRouter
from balo_engine.domains.audio import AudioDomain
from balo_engine.domains.display import DisplayDomain
from balo_engine.domains.theme import ThemeDomain
from balo_engine.domains.system_info import SystemInfoDomain
from balo_engine.domains.vision import VisionDomain
from balo_engine.domains.voice import VoiceDomain
from balo_engine.config import DEFAULT_MODEL


def _find_rust_harness() -> Optional[str]:
    import shutil
    # Always use the declarative Nix package from PATH — never a repo `target/release` artifact.
    return shutil.which("balonixos-orchestrator")


def run_harness_analyze(prompt: str) -> int:
    rust_bin = _find_rust_harness()
    if not rust_bin:
        print("✗ balonixos-orchestrator Binary nicht gefunden.", file=sys.stderr)
        return 1

    proc = subprocess.Popen([rust_bin, "harness", "route", prompt], stdout=subprocess.PIPE, text=True)
    full_resp = []
    for line in proc.stdout:
        line_str = line.strip()
        if not line_str:
            continue
        try:
            data = json.loads(line_str)
            mtype = data.get("type")
            if mtype == "stream_delta":
                delta = data.get("delta", "")
                sys.stdout.write(delta)
                sys.stdout.flush()
                full_resp.append(delta)
            elif mtype == "stream_done":
                if not full_resp:
                    print(data.get("response", ""))
                else:
                    print()
            elif mtype == "intent":
                summary = data.get("summary", "System-Aktion erkannt")
                patch = data.get("validation", {}).get("patch", {})
                print(f"⚡ {summary}")
                if patch and patch.get("diff"):
                    print(patch["diff"])
            elif mtype in ("chat", "agent_response"):
                print(data.get("reply") or data.get("response", ""))
        except Exception:
            print(line_str)
    proc.wait()
    return proc.returncode


def run_harness_apply(intent_str: str) -> int:
    rust_bin = _find_rust_harness()
    if not rust_bin:
        print("✗ balonixos-orchestrator Binary nicht gefunden.", file=sys.stderr)
        return 1

    proc = subprocess.run([rust_bin, "harness", "apply", intent_str])
    return proc.returncode


def main(args: Optional[List[str]] = None) -> int:
    if args is None:
        args = sys.argv[1:]

    # Auto-route direct queries or prompts like `balo "wie viel RAM ist frei?"` to `ask`
    known_commands = {
        "context", "quick-reply", "type-focus", "mcp", "audio", "display",
        "theme", "sysinfo", "system", "vision", "voice", "ask", "chat",
        "harness", "status", "-h", "--help", "--version", "-v"
    }
    if args and args[0] not in known_commands and not args[0].startswith("-"):
        args = ["ask"] + args

    parser = argparse.ArgumentParser(
        prog="balo-engine",
        description="BalonixOS Agentic Desktop Engine — Interactive Co-Pilot & MCP Hub",
    )
    parser.add_argument("--version", action="version", version=f"balo-engine v{__version__}")

    subparsers = parser.add_subparsers(dest="command", help="Verfügbare Befehle")

    # Command: ask / chat
    cmd_ask = subparsers.add_parser("ask", help="Stellt eine Frage an Balo mit Desktop-Kontext")
    cmd_ask.add_argument("query", nargs="+", help="Frage oder Anweisung an Balo")

    cmd_chat = subparsers.add_parser("chat", help="Alias für ask")
    cmd_chat.add_argument("query", nargs="+", help="Frage oder Anweisung an Balo")

    # Command: harness
    cmd_harness = subparsers.add_parser("harness", help="BalonixOS System-Harness (analyze, apply)")
    harness_sub = cmd_harness.add_subparsers(dest="harness_subcommand")
    cmd_h_ana = harness_sub.add_parser("analyze", help="Klassifiziert Prompt und generiert Intent/Diff")
    cmd_h_ana.add_argument("prompt", help="Benutzer-Aktion")
    cmd_h_app = harness_sub.add_parser("apply", help="Wendet validierten Intent deklarativ an")
    cmd_h_app.add_argument("intent", help="JSON-Intent")

    # Command: status
    subparsers.add_parser("status", help="Kompakter Desktop- und System-Snapshot")

    # Command: context
    cmd_context = subparsers.add_parser("context", help="Gibt aktuellen Desktop- und Fensterkontext aus")
    cmd_context.add_argument("--raw", action="store_true", help="Gibt unformatiertes JSON aus")

    # Command: quick-reply
    cmd_reply = subparsers.add_parser("quick-reply", help="Liest Kontext/Markierung und tippt Antwort ins aktive Feld")
    cmd_reply.add_argument("--model", default=DEFAULT_MODEL, help="Verwendetes Modell")

    # Command: type-focus
    cmd_type = subparsers.add_parser("type-focus", help="Injiziert Text ins aktive Wayland-Fenster")
    cmd_type.add_argument("text", help="Einzufügender Text")
    cmd_type.add_argument("--force", action="store_true", help="Erlaubt Injektion auch in Terminal-Fenster")

    # Command: mcp
    cmd_mcp = subparsers.add_parser("mcp", help="Verwaltet und ruft MCP-Werkzeuge auf")
    mcp_sub = cmd_mcp.add_subparsers(dest="mcp_subcommand")

    mcp_sub.add_parser("list", help="Listet alle verfügbaren MCP-Werkzeuge auf")

    cmd_mcp_call = mcp_sub.add_parser("call", help="Führt ein MCP-Werkzeug aus")
    cmd_mcp_call.add_argument("tool", help="Name des Werkzeugs")
    cmd_mcp_call.add_argument("arguments", nargs="?", default="{}", help="JSON-kodierte Argumente")

    # Command: audio
    cmd_audio = subparsers.add_parser("audio", help="Verwaltet Audio-Geräte, Lautstärke und 3D HRTF Surround")
    audio_sub = cmd_audio.add_subparsers(dest="audio_subcommand")

    audio_sub.add_parser("status", help="Gibt vollständigen Audio-Status (Sinks, Sources, Lautstärke, 3D) aus")
    audio_sub.add_parser("cycle-sink", help="Wechselt zum nächsten Audio-Ausgang")
    audio_sub.add_parser("cycle-source", help="Wechselt zum nächsten Mikrofon")

    cmd_audio_vol = audio_sub.add_parser("volume", help="Setzt oder ändert Lautstärke")
    cmd_audio_vol.add_argument("value", help="Lautstärkewert (z.B. '50%%', '+5%%', '-5%%')")

    audio_sub.add_parser("mute", help="Schaltet Stummschaltung um")

    cmd_surround = audio_sub.add_parser("surround", help="Verwaltet 3D HRTF Raumklang-Profile")
    surround_sub = cmd_surround.add_subparsers(dest="surround_subcommand")
    surround_sub.add_parser("list", help="Listet alle verfügbaren FOSS 3D HRTF Profile auf")
    surround_sub.add_parser("toggle", help="Schaltet 3D Surround an/aus (Stereo)")
    cmd_surround_set = surround_sub.add_parser("set", help="Aktiviert ein bestimmtes 3D HRTF Profil")
    cmd_surround_set.add_argument("profile", help="Profil-ID (z. B. 'hear', 'oal_dflt', 'oal+', 'Stereo')")

    # Command: display
    cmd_display = subparsers.add_parser("display", help="Verwaltet Monitore, Skalierung, Rotation, Caffeine & Performance")
    disp_sub = cmd_display.add_subparsers(dest="display_subcommand")

    disp_sub.add_parser("status", help="Gibt aktuellen Display-Status (Monitore, Skalierung, Caffeine, Performance) aus")

    cmd_disp_rotate = disp_sub.add_parser("rotate", help="Dreht den fokussierten oder angegebenen Monitor")
    cmd_disp_rotate.add_argument("mode", nargs="?", default="cw", help="Drehungs-Modus: cw, ccw, 180, normal")
    cmd_disp_rotate.add_argument("--port", help="Optionaler Monitor-Port (z. B. DP-1, HDMI-A-1)")

    cmd_disp_scale = disp_sub.add_parser("scale", help="Passt die Skalierung an (+, -, 1.25, 125%%)")
    cmd_disp_scale.add_argument("value", help="Skalierungswert wie '+', '-', '1.25' oder '125%%'")
    cmd_disp_scale.add_argument("--port", help="Optionaler Monitor-Port")

    disp_sub.add_parser("caffeine", help="Schaltet Caffeine / Idle-Inhibit an/aus")

    # Command: theme
    cmd_theme = subparsers.add_parser("theme", help="Verwaltet Matugen Farbpaletten, Dark/Light, Wallpaper und Schriften")
    theme_sub = cmd_theme.add_subparsers(dest="theme_subcommand")

    theme_sub.add_parser("status", help="Gibt vollständigen Theming- und Schrift-Status aus")
    theme_sub.add_parser("toggle", help="Schaltet zwischen Dunkel- und Hellmodus um")

    cmd_theme_mode = theme_sub.add_parser("mode", help="Setzt Modus explizit auf dark oder light")
    cmd_theme_mode.add_argument("mode", choices=["dark", "light"], help="dark oder light")

    cmd_theme_scheme = theme_sub.add_parser("scheme", help="Setzt Matugen Farbschema-Typ")
    cmd_theme_scheme.add_argument("scheme", help="Farbschema wie scheme-vibrant, scheme-tonal-spot etc.")

    theme_sub.add_parser("wallpaper", help="Wechselt zum nächsten Wallpaper und aktualisiert Farben")
    theme_sub.add_parser("refresh", help="Generiert Matugen-Farben für das aktuelle Wallpaper neu")

    cmd_theme_font = theme_sub.add_parser("font", help="Setzt die systemweite Schriftart")
    cmd_theme_font.add_argument("font", nargs="?", default=None, help="Schriftfamilie wie Geist, Inter, Iosevka Nerd Font")
    cmd_theme_font.add_argument("--size", type=int, help="Optionale Schriftgröße in pt")

    # Command: sysinfo / system
    cmd_sysinfo = subparsers.add_parser("sysinfo", aliases=["system"], help="Hardware-Telemetrie, NixOS-Generationen, Medien & Kompakt-Snapshot")
    sys_sub = cmd_sysinfo.add_subparsers(dest="sysinfo_subcommand")

    sys_sub.add_parser("hardware", help="GPU, CPU, RAM, Akku & Uptime Status")
    sys_sub.add_parser("nixos", help="Aktuelle NixOS-Generation & Generations-Historie")
    sys_sub.add_parser("compact", help="Ultra-kompakter LLM State Snapshot (< 100 Tokens)")

    cmd_sys_media = sys_sub.add_parser("media", help="Medienplayer-Status & Steuerung")
    cmd_sys_media.add_argument("action", nargs="?", default="status", choices=["status", "play-pause", "next", "previous", "stop"], help="Medien-Aktion")

    # Command: vision
    cmd_vision = subparsers.add_parser("vision", help="Multimodale Bildschirm- und Fenster-Erfassung")
    vis_sub = cmd_vision.add_subparsers(dest="vision_subcommand")

    cmd_vis_win = vis_sub.add_parser("window", help="Erfasst das aktuell fokussierte Fenster (mit SecretShield)")
    cmd_vis_win.add_argument("--max-dim", type=int, default=1024, help="Maximale Bilddimension")
    cmd_vis_win.add_argument("--quality", type=int, default=80, help="JPEG-Qualität (1-100)")

    cmd_vis_scr = vis_sub.add_parser("screen", help="Erfasst den aktiven oder angegebenen Monitor")
    cmd_vis_scr.add_argument("--output", default=None, help="Monitor-Name (z. B. HDMI-A-1)")
    cmd_vis_scr.add_argument("--max-dim", type=int, default=1280, help="Maximale Bilddimension")
    cmd_vis_scr.add_argument("--quality", type=int, default=80, help="JPEG-Qualität (1-100)")

    cmd_vis_b64 = vis_sub.add_parser("base64", help="Gibt Base64-String des Bildes für VLM-Prompts aus")
    cmd_vis_b64.add_argument("--target", choices=["window", "screen"], default="window", help="Ziel der Aufnahme")

    # Command: voice
    cmd_voice = subparsers.add_parser("voice", help="Sprachsynthese (TTS) und Audioaufnahme (STT) via PipeWire")
    voice_sub = cmd_voice.add_subparsers(dest="voice_subcommand")

    voice_sub.add_parser("status", help="Status der verfügbaren TTS/STT-Engines")

    cmd_voice_speak = voice_sub.add_parser("speak", help="Liest einen Text laut vor (mit SecretShield)")
    cmd_voice_speak.add_argument("text", help="Vorzulesender Text")
    cmd_voice_speak.add_argument("--engine", default="auto", choices=["auto", "spd-say", "piper"], help="TTS-Engine")
    cmd_voice_speak.add_argument("--speed", type=float, default=1.0, help="Sprechgeschwindigkeit (1.0 = normal)")

    cmd_voice_record = voice_sub.add_parser("record", help="Nimmt Mikrofon-Audio über PipeWire auf")
    cmd_voice_record.add_argument("--duration", type=float, default=3.0, help="Aufnahmedauer in Sekunden")
    cmd_voice_record.add_argument("--output", default=None, help="Dateiname der Aufnahme")

    parsed = parser.parse_args(args)

    if not parsed.command:
        parser.print_help()
        return 0

    if parsed.command in ("ask", "chat"):
        prompt = " ".join(parsed.query)
        return run_harness_analyze(prompt)

    elif parsed.command == "harness":
        if parsed.harness_subcommand == "analyze":
            return run_harness_analyze(parsed.prompt)
        elif parsed.harness_subcommand == "apply":
            return run_harness_apply(parsed.intent)
        else:
            cmd_harness.print_help()
            return 0

    elif parsed.command == "status":
        snap = SystemInfoDomain.get_compact_snapshot()
        print(json.dumps(snap, indent=2, ensure_ascii=False))
        return 0

    elif parsed.command == "context":
        ctx = ContextEngine.get_full_context()
        if parsed.raw:
            print(json.dumps(ctx))
        else:
            print(json.dumps(ctx, indent=2, ensure_ascii=False))
        return 0

    elif parsed.command == "quick-reply":
        res = LLMRouter.quick_reply(model=parsed.model)
        if res.get("success"):
            print(f"✓ Antwort erfolgreich injiziert: {res.get('generated_text')}")
            return 0
        else:
            print(f"✗ Fehler: {res.get('error')}", file=sys.stderr)
            return 1

    elif parsed.command == "type-focus":
        res = ActionEngine.type_into_focus(parsed.text, force=parsed.force)
        if res.get("success"):
            print("✓ Text erfolgreich eingefügt.")
            return 0
        else:
            print(f"✗ Fehler: {res.get('error')}", file=sys.stderr)
            return 1

    elif parsed.command == "mcp":
        if parsed.mcp_subcommand == "list":
            tools = MCPHub.list_all_tools()
            print(json.dumps(tools, indent=2, ensure_ascii=False))
            return 0
        elif parsed.mcp_subcommand == "call":
            try:
                args_dict = json.loads(parsed.arguments)
            except Exception as e:
                print(f"✗ Ungültiges JSON in Argumenten: {e}", file=sys.stderr)
                return 1
            res = MCPHub.call_tool(parsed.tool, args_dict)
            print(json.dumps(res, indent=2, ensure_ascii=False))
            return 0 if "error" not in res else 1
        else:
            cmd_mcp.print_help()
            return 0

    elif parsed.command == "audio":
        if parsed.audio_subcommand == "status":
            st = AudioDomain.get_status()
            print(json.dumps(st, indent=2, ensure_ascii=False))
            return 0
        elif parsed.audio_subcommand == "cycle-sink":
            res = AudioDomain.cycle_sink()
            return 0 if res.get("success") else 1
        elif parsed.audio_subcommand == "cycle-source":
            res = AudioDomain.cycle_source()
            return 0 if res.get("success") else 1
        elif parsed.audio_subcommand == "volume":
            res = AudioDomain.set_volume(parsed.value)
            return 0 if res.get("success") else 1
        elif parsed.audio_subcommand == "mute":
            res = AudioDomain.toggle_mute()
            return 0 if res.get("success") else 1
        elif parsed.audio_subcommand == "surround":
            if parsed.surround_subcommand == "list":
                profs = AudioDomain.get_surround_profiles()
                print(json.dumps(profs, indent=2, ensure_ascii=False))
                return 0
            elif parsed.surround_subcommand == "toggle":
                res = AudioDomain.toggle_surround()
                return 0 if res.get("success") else 1
            elif parsed.surround_subcommand == "set":
                res = AudioDomain.set_surround_profile(parsed.profile)
                return 0 if res.get("success") else 1
            else:
                cmd_surround.print_help()
                return 0
        else:
            cmd_audio.print_help()
            return 0

    elif parsed.command == "display":
        if parsed.display_subcommand == "status":
            st = DisplayDomain.get_status()
            print(json.dumps(st, indent=2, ensure_ascii=False))
            return 0
        elif parsed.display_subcommand == "rotate":
            res = DisplayDomain.rotate_monitor(port=parsed.port, mode=parsed.mode)
            return 0 if res.get("success") else 1
        elif parsed.display_subcommand == "scale":
            res = DisplayDomain.adjust_scale(port=parsed.port, val_or_delta=parsed.value)
            return 0 if res.get("success") else 1
        elif parsed.display_subcommand == "caffeine":
            res = DisplayDomain.toggle_idle_inhibit()
            return 0 if res.get("success") else 1
        else:
            cmd_display.print_help()
            return 0

    elif parsed.command == "theme":
        if parsed.theme_subcommand == "status":
            st = ThemeDomain.get_status()
            print(json.dumps(st, indent=2, ensure_ascii=False))
            return 0
        elif parsed.theme_subcommand == "toggle":
            res = ThemeDomain.toggle_mode()
            return 0 if res.get("success") else 1
        elif parsed.theme_subcommand == "mode":
            res = ThemeDomain.set_mode(parsed.mode)
            return 0 if res.get("success") else 1
        elif parsed.theme_subcommand == "scheme":
            res = ThemeDomain.set_scheme(parsed.scheme)
            return 0 if res.get("success") else 1
        elif parsed.theme_subcommand == "wallpaper":
            res = ThemeDomain.cycle_wallpaper()
            return 0 if res.get("success") else 1
        elif parsed.theme_subcommand == "refresh":
            res = ThemeDomain.refresh()
            return 0 if res.get("success") else 1
        elif parsed.theme_subcommand == "font":
            res = ThemeDomain.set_font(parsed.font, font_size=parsed.size)
            return 0 if res.get("success") else 1
        else:
            cmd_theme.print_help()
            return 0

    elif parsed.command in ["sysinfo", "system"]:
        if parsed.sysinfo_subcommand == "hardware":
            hw = SystemInfoDomain.get_hardware_status()
            print(json.dumps(hw, indent=2, ensure_ascii=False))
            return 0
        elif parsed.sysinfo_subcommand == "nixos":
            nix = SystemInfoDomain.get_nixos_status()
            print(json.dumps(nix, indent=2, ensure_ascii=False))
            return 0
        elif parsed.sysinfo_subcommand == "compact":
            snap = SystemInfoDomain.get_compact_snapshot()
            print(json.dumps(snap, separators=(',', ':'), ensure_ascii=False))
            return 0
        elif parsed.sysinfo_subcommand == "media":
            if parsed.action == "status":
                m = SystemInfoDomain.get_media_status()
                print(json.dumps(m, indent=2, ensure_ascii=False))
                return 0
            else:
                res = SystemInfoDomain.control_media(parsed.action)
                return 0 if res.get("success") else 1
        else:
            cmd_sysinfo.print_help()
            return 0

    elif parsed.command == "vision":
        if parsed.vision_subcommand == "window":
            res = VisionDomain.capture_window(max_dim=parsed.max_dim, quality=parsed.quality)
            print(json.dumps(res, indent=2, ensure_ascii=False))
            return 0 if res.get("success") else 1
        elif parsed.vision_subcommand == "screen":
            res = VisionDomain.capture_screen(output_name=parsed.output, max_dim=parsed.max_dim, quality=parsed.quality)
            print(json.dumps(res, indent=2, ensure_ascii=False))
            return 0 if res.get("success") else 1
        elif parsed.vision_subcommand == "base64":
            if parsed.target == "window":
                shot = VisionDomain.capture_window()
            else:
                shot = VisionDomain.capture_screen()
            if not shot.get("success"):
                print(f"✗ Fehler bei Aufnahme: {shot.get('error')}", file=sys.stderr)
                return 1
            b64 = VisionDomain.get_base64_image(shot["path"])
            print(b64 or "")
            return 0 if b64 else 1
        else:
            cmd_vision.print_help()
            return 0

    elif parsed.command == "voice":
        if parsed.voice_subcommand == "status":
            st = VoiceDomain.get_status()
            print(json.dumps(st, indent=2, ensure_ascii=False))
            return 0
        elif parsed.voice_subcommand == "speak":
            res = VoiceDomain.speak(text=parsed.text, engine=parsed.engine, speed=parsed.speed)
            print(json.dumps(res, indent=2, ensure_ascii=False))
            return 0 if res.get("success") else 1
        elif parsed.voice_subcommand == "record":
            res = VoiceDomain.record(duration_s=parsed.duration, filename=parsed.output)
            print(json.dumps(res, indent=2, ensure_ascii=False))
            return 0 if res.get("success") else 1
        else:
            cmd_voice.print_help()
            return 0

    return 0


if __name__ == "__main__":
    sys.exit(main())
