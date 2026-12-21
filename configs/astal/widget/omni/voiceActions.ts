import { Variable } from "astal";
import { Gtk } from "astal/gtk4";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { ORCHESTRATOR_BIN, SCRIPTS_DIR } from "../../service/paths";

export interface VoiceControllerDeps {
    isRecording: Variable<boolean>;
    isSpeaking: Variable<boolean>;
    isLoading: Variable<boolean>;
    statusTitle: Variable<string>;
    baloResponse: Variable<string>;
    getPromptEntry: () => Gtk.Entry | null;
    onVoiceTranscript: (text: string) => void;
}

export function createVoiceController(deps: VoiceControllerDeps) {
    let speakProc: Gio.Subprocess | null = null;

    function resolveVoiceCmd(subArgs: string[]): string[] {
        if (GLib.find_program_in_path("balonix-voice")) {
            return ["balonix-voice", ...subArgs];
        }
        if (GLib.file_test(`${ORCHESTRATOR_BIN}`, GLib.FileTest.IS_EXECUTABLE)) {
            return [`${ORCHESTRATOR_BIN}`, "voice", ...subArgs];
        }
        const script = `${SCRIPTS_DIR}/desktop_apps/whisper_dictate.py`;
        if (subArgs[0] === "pill-start") return ["python3", script, "--start-record"];
        if (subArgs[0] === "pill-stop") return ["python3", script, "--stop-and-transcribe"];
        return ["python3", script, "--dictate"];
    }

    function stopSpeakProcess() {
        if (speakProc) {
            try { speakProc.force_exit(); } catch (_) {}
            speakProc = null;
        }
        try {
            const voiceBin = GLib.find_program_in_path("balonix-voice");
            const hasOrch = GLib.file_test(`${ORCHESTRATOR_BIN}`, GLib.FileTest.IS_EXECUTABLE);
            if (voiceBin) {
                GLib.spawn_async(null, ["balonix-voice", "stop"], null, GLib.SpawnFlags.SEARCH_PATH, null);
            } else if (hasOrch) {
                GLib.spawn_async(null, [`${ORCHESTRATOR_BIN}`, "voice", "stop"], null, GLib.SpawnFlags.SEARCH_PATH, null);
            }
        } catch (_) {}
        deps.isSpeaking.set(false);
    }

    function speakTextWithVoice(rawText: string, ifAuto: boolean) {
        const body = (rawText || "").trim();
        if (!body) return;
        const voiceBin = GLib.find_program_in_path("balonix-voice");
        const hasOrch = GLib.file_test(`${ORCHESTRATOR_BIN}`, GLib.FileTest.IS_EXECUTABLE);
        if (!voiceBin && !hasOrch) return;

        stopSpeakProcess();
        const args = ["speak", ...(ifAuto ? ["--if-auto"] : []), body];
        const argv = voiceBin ? ["balonix-voice", ...args] : [`${ORCHESTRATOR_BIN}`, "voice", ...args];
        try {
            const sub = new Gio.Subprocess({
                argv,
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            });
            sub.init(null);
            speakProc = sub;
            deps.isSpeaking.set(true);
            sub.wait_check_async(null, () => {
                if (speakProc === sub) {
                    speakProc = null;
                    deps.isSpeaking.set(false);
                }
            });
        } catch (_) {
            speakProc = null;
            deps.isSpeaking.set(false);
        }
    }

    function toggleSpeakResponse() {
        if (deps.isSpeaking.get()) {
            stopSpeakProcess();
            return;
        }
        speakTextWithVoice(deps.baloResponse.get(), false);
    }

    function toggleVoiceRecording() {
        if (!deps.isRecording.get()) {
            deps.isRecording.set(true);
            const argv = resolveVoiceCmd(["pill-start"]);
            try {
                GLib.spawn_async(null, argv, null, GLib.SpawnFlags.SEARCH_PATH, null);
            } catch (_) {
                deps.isRecording.set(false);
            }
            return;
        }

        deps.isRecording.set(false);
        deps.isLoading.set(true);
        deps.statusTitle.set("Transkribiere…");
        const argv = resolveVoiceCmd(["pill-stop"]);
        try {
            const sub = new Gio.Subprocess({
                argv,
                flags: Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            });
            sub.init(null);
            sub.communicate_utf8_async(null, null, (_proc, res) => {
                try {
                    const [, stdout] = sub.communicate_utf8_finish(res);
                    deps.isLoading.set(false);
                    if (stdout) {
                        const parsed = JSON.parse(stdout.trim());
                        const text = (parsed.text || "").trim();
                        if (text) {
                            deps.getPromptEntry()?.set_text(text);
                            deps.onVoiceTranscript(text);
                        }
                    }
                } catch (_) {
                    deps.isLoading.set(false);
                }
            });
        } catch (_) {
            deps.isLoading.set(false);
        }
    }

    return {
        stopSpeakProcess,
        speakTextWithVoice,
        toggleSpeakResponse,
        toggleVoiceRecording,
    };
}
