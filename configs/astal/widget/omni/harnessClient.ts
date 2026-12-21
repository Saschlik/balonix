import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { CONFIGS_DIR, MATUGEN_DIR } from "../../service/paths";
import { extractBaloTelemetryAndBody } from "../OmniFormatters";

/**
 * Balonix-Marke für die Leiste: bevorzugt die von Matugen eingefärbte
 * Variante, sonst das Repo-Asset.
 */
export function balonixLogoPath(): string {
    const gen = `${MATUGEN_DIR}/balonix-logo.svg`;
    return GLib.file_test(gen, GLib.FileTest.EXISTS)
        ? gen
        : `${CONFIGS_DIR}/astal/assets/balonix-logo.svg`;
}

export function formatEpochTime(epochSec?: number | null): string {
    if (!epochSec || typeof epochSec !== "number") return "";
    try {
        const dt = GLib.DateTime.new_from_unix_local(epochSec);
        return dt ? (dt.format("%H:%M:%S") || "") : "";
    } catch {
        return "";
    }
}

export function resolveHarnessSocketPath(): string | null {
    const runtimeDir = GLib.getenv("XDG_RUNTIME_DIR") || `/run/user/${GLib.getenv("UID") || "1000"}`;
    const primary = `${runtimeDir}/balonix-harness.sock`;
    if (GLib.file_test(primary, GLib.FileTest.EXISTS)) return primary;
    const fallback = `${GLib.get_home_dir()}/.local/state/balonix/balonix-harness.sock`;
    if (GLib.file_test(fallback, GLib.FileTest.EXISTS)) return fallback;
    return null;
}

export function queryHarnessSocketOrSubprocess(
    mode: "live-search" | "route",
    query: string,
    fallbackCmd: string[],
    useSocket: boolean,
    cancellable: Gio.Cancellable | null,
    onSubprocessSpawned: (proc: Gio.Subprocess) => void,
    onResult: (stdout: string | null, err: any | null) => void,
) {
    const runSubprocess = () => {
        try {
            const proc = Gio.Subprocess.new(
                fallbackCmd,
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            );
            onSubprocessSpawned(proc);
            proc.communicate_utf8_async(null, cancellable, (source, res) => {
                try {
                    const [, stdout] = source!.communicate_utf8_finish(res);
                    onResult(stdout ?? "", null);
                } catch (e) {
                    onResult(null, e);
                }
            });
        } catch (e) {
            onResult(null, e);
        }
    };

    const sockPath = useSocket ? resolveHarnessSocketPath() : null;
    if (!sockPath) {
        runSubprocess();
        return;
    }

    try {
        const client = new Gio.SocketClient();
        const addr = Gio.UnixSocketAddress.new(sockPath);
        client.connect_async(addr, cancellable, (src, res) => {
            try {
                const conn = src!.connect_finish(res);
                const payload = JSON.stringify({ mode, query }) + "\n";
                const outStream = conn.get_output_stream();
                outStream.write_all(new TextEncoder().encode(payload), cancellable);
                outStream.flush(cancellable);

                const dataIn = Gio.DataInputStream.new(conn.get_input_stream());
                dataIn.read_line_async(GLib.PRIORITY_DEFAULT, cancellable, (dSrc, dRes) => {
                    try {
                        const [lineBytes] = dSrc!.read_line_finish(dRes);
                        try { conn.close(null); } catch (_) {}
                        if (lineBytes) {
                            const text = new TextDecoder().decode(lineBytes);
                            onResult(text, null);
                        } else {
                            runSubprocess();
                        }
                    } catch (_e: any) {
                        try { conn.close(null); } catch (_) {}
                        if (cancellable?.is_cancelled()) return;
                        runSubprocess();
                    }
                });
            } catch (_) {
                if (cancellable?.is_cancelled()) return;
                runSubprocess();
            }
        });
    } catch (_) {
        runSubprocess();
    }
}

export interface ParsedRouteResponse {
    text: string;
    title: string;
    latency: string;
    tooltip: string;
    artifacts: any[];
    abChoices: any[];
    sources: any[];
    pendingIntent: any | null;
    transactionCard: any | null;
}

export function parseHarnessRouteResponse(stdout: string | null, err: any | null): ParsedRouteResponse {
    const res: ParsedRouteResponse = {
        text: "",
        title: "Antwort",
        latency: "",
        tooltip: "",
        artifacts: [],
        abChoices: [],
        sources: [],
        pendingIntent: null,
        transactionCard: null,
    };

    if (err) {
        res.title = "Fehler";
        res.text = `Fehler bei der Anfrage: ${err.message ?? String(err)}`;
        return res;
    }

    if (!stdout || stdout.trim().length === 0) {
        res.title = "Antwort";
        res.text = "Balo: Fertig.";
        return res;
    }

    try {
        const parsed = JSON.parse(stdout.trim());
        if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
            if (parsed.type === "intent" && parsed.intent) {
                const rawReply = parsed.reply || parsed.response || parsed.summary || parsed.intent.tldr_summary || "";
                const extracted = extractBaloTelemetryAndBody(
                    rawReply,
                    parsed.disclaimer?.title || parsed.intent.transaction_title || "Transaktions-Vorschau",
                    parsed.latency_ms,
                );
                res.title = extracted.title;
                res.latency = extracted.latencyLabel;
                res.tooltip = extracted.fullStage;
                res.text = extracted.body;
                res.pendingIntent = {
                    ...parsed.intent,
                    disclaimer: parsed.disclaimer || null,
                };
            } else if (parsed.type === "intent_matched") {
                res.title = "Deklarativer Patch bereit";
                res.text = `Intent erkannt: ${parsed.intent?.name || parsed.description || "Aktion ausgeführt"}`;
            } else {
                const rawReply =
                    (typeof parsed.reply === "string" && parsed.reply) ||
                    (typeof parsed.response === "string" && parsed.response) ||
                    (typeof parsed.summary === "string" && parsed.summary) ||
                    (typeof parsed.message === "string" && parsed.message) ||
                    (typeof parsed.error === "string" && parsed.error) ||
                    "";
                if (Array.isArray(parsed.artifacts) && parsed.artifacts.length > 0) {
                    res.artifacts = parsed.artifacts;
                }
                if (Array.isArray(parsed.ab_choices) && parsed.ab_choices.length > 0) {
                    res.abChoices = parsed.ab_choices;
                }
                if (Array.isArray(parsed.sources)) {
                    res.sources = parsed.sources;
                }
                if (parsed.transaction && typeof parsed.transaction === "object") {
                    res.transactionCard = parsed.transaction;
                }

                const extracted = extractBaloTelemetryAndBody(
                    rawReply,
                    parsed.stage_name,
                    parsed.latency_ms,
                );
                res.title = extracted.title;
                res.latency = extracted.latencyLabel;
                res.tooltip = extracted.fullStage;
                res.text = extracted.body;

                if (
                    !res.text &&
                    res.artifacts.length === 0 &&
                    res.abChoices.length === 0 &&
                    !res.pendingIntent &&
                    !res.transactionCard
                ) {
                    res.title = "Hinweis";
                    res.text =
                        "Balo konnte keine Aktion ausführen (leere Modell-Antwort). Bitte formuliere die Anweisung kurz um oder versuche es erneut.";
                }
            }
        } else if (Array.isArray(parsed) && parsed.length > 0) {
            res.title = "Gefundene Treffer & Dateien";
            res.artifacts = parsed;
            res.text = `${parsed.length} passende Dateien gefunden.`;
        } else {
            res.title = "Antwort";
            res.text = stdout.trim();
        }
    } catch {
        res.title = "Antwort";
        res.text = stdout.trim();
    }

    return res;
}
