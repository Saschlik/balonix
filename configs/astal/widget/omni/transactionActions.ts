import { Variable } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { ORCHESTRATOR_BIN } from "../../service/paths";

export interface TransactionControllerDeps {
    pendingIntent: Variable<any | null>;
    transactionCard: Variable<any | null>;
    diffExpanded: Variable<boolean>;
    txBusy: Variable<boolean>;
    logoSpin: Variable<boolean>;
    statusTitle: Variable<string>;
    baloResponse: Variable<string>;
    userPrompt: Variable<string>;
    artifacts: Variable<any[]>;
    computeNeededOutputHeight: (text: string, arts: any[]) => number;
    animateCardHeight: (h: number) => void;
    refreshOutputTextAndHeight: (text: string) => void;
}

export function createTransactionController(deps: TransactionControllerDeps) {
    function toggleTransactionDiff() {
        deps.diffExpanded.set(!deps.diffExpanded.get());
        const text = deps.baloResponse.get();
        deps.animateCardHeight(deps.computeNeededOutputHeight(text, deps.artifacts.get()));
    }

    function discardPendingIntent() {
        if (deps.txBusy.get()) return;
        const discarded = deps.pendingIntent.get();
        const phrase = (deps.userPrompt.get() || "").trim();
        deps.pendingIntent.set(null);
        deps.diffExpanded.set(false);
        deps.statusTitle.set("Transaktion verworfen");
        deps.refreshOutputTextAndHeight("Transaktion verworfen — es wurden keine Dateien verändert.");
        const orchBin = `${ORCHESTRATOR_BIN}`;
        if (discarded && GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE)) {
            const summary = discarded.tldr_summary || discarded.transaction_title || phrase;
            if (phrase || summary) {
                try {
                    const proc = Gio.Subprocess.new(
                        [orchBin, "harness", "record-discard", phrase || summary, summary],
                        Gio.SubprocessFlags.NONE,
                    );
                    proc.wait_async(null, () => {});
                } catch (_) {}
            }
        }
    }

    function applyPendingIntent() {
        const intent = deps.pendingIntent.get();
        if (!intent || !intent.valid || deps.txBusy.get()) return;
        const orchBin = `${ORCHESTRATOR_BIN}`;
        if (!GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE)) return;

        const { disclaimer: _ignored, ...bundle } = intent;
        deps.txBusy.set(true);
        deps.logoSpin.set(true);
        deps.statusTitle.set("APPLYING TRANSACTION…");

        try {
            const proc = Gio.Subprocess.new(
                [orchBin, "harness", "apply", JSON.stringify(bundle)],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            );
            proc.communicate_utf8_async(null, null, (source, res) => {
                deps.txBusy.set(false);
                deps.logoSpin.set(false);
                try {
                    const [, stdout] = source!.communicate_utf8_finish(res);
                    const parsed = JSON.parse((stdout || "").trim() || "{}");
                    if (parsed.success) {
                        deps.pendingIntent.set(null);
                        deps.diffExpanded.set(false);
                        deps.statusTitle.set("Transaktion ausgeführt");
                        const fallbackCard = {
                            tx_id: "tx",
                            status: "executed",
                            summary: bundle.tldr_summary || "Änderung angewendet",
                            timestamp_epoch: Math.floor(Date.now() / 1000),
                            files_count: Array.isArray(bundle.mutations) ? bundle.mutations.length : 1,
                            reversible: true,
                        };
                        deps.transactionCard.set(parsed.transaction || fallbackCard);
                        deps.refreshOutputTextAndHeight(parsed.message || bundle.tldr_summary || "Änderung angewendet.");
                    } else {
                        deps.statusTitle.set("Transaktion blockiert");
                        deps.refreshOutputTextAndHeight(`⚠️ ${parsed.error || "Transaktion konnte nicht angewendet werden."}`);
                    }
                } catch (e: any) {
                    deps.statusTitle.set("Fehler");
                    deps.refreshOutputTextAndHeight(`⚠️ Transaktion fehlgeschlagen: ${e.message}`);
                }
            });
        } catch (e: any) {
            deps.txBusy.set(false);
            deps.logoSpin.set(false);
            deps.statusTitle.set("Fehler");
            deps.refreshOutputTextAndHeight(`⚠️ Transaktion fehlgeschlagen: ${e.message}`);
        }
    }

    function triggerTransactionUndo() {
        const tx = deps.transactionCard.get();
        if (!tx || tx.status !== "executed" || !tx.reversible || deps.txBusy.get()) return;
        const orchBin = `${ORCHESTRATOR_BIN}`;
        if (!GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE)) return;

        deps.txBusy.set(true);
        deps.logoSpin.set(true);
        deps.statusTitle.set("ROLLING BACK…");

        try {
            const proc = Gio.Subprocess.new(
                [orchBin, "harness", "undo"],
                Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_PIPE,
            );
            proc.communicate_utf8_async(null, null, (source, res) => {
                deps.txBusy.set(false);
                deps.logoSpin.set(false);
                try {
                    const [, stdout] = source!.communicate_utf8_finish(res);
                    const parsed = JSON.parse((stdout || "").trim() || "{}");
                    if (parsed.success) {
                        deps.statusTitle.set("Rückgängig gemacht");
                        deps.transactionCard.set(
                            parsed.transaction || {
                                ...tx,
                                status: "undone",
                                reversible: false,
                                undone_at_epoch: Math.floor(Date.now() / 1000),
                            },
                        );
                        deps.refreshOutputTextAndHeight(
                            `↺ ${parsed.message || "Vorheriger Dateizustand via Btrfs-Snapshot wiederhergestellt."}`,
                        );
                    } else {
                        deps.statusTitle.set("Undo nicht möglich");
                        deps.refreshOutputTextAndHeight(`ℹ️ ${parsed.error || "Kein Undo-Snapshot gefunden."}`);
                    }
                } catch (e: any) {
                    deps.statusTitle.set("Fehler");
                    deps.refreshOutputTextAndHeight(`⚠️ Undo fehlgeschlagen: ${e.message}`);
                }
            });
        } catch (e: any) {
            deps.txBusy.set(false);
            deps.logoSpin.set(false);
            deps.statusTitle.set("Fehler");
            deps.refreshOutputTextAndHeight(`⚠️ Undo fehlgeschlagen: ${e.message}`);
        }
    }

    return {
        toggleTransactionDiff,
        discardPendingIntent,
        applyPendingIntent,
        triggerTransactionUndo,
    };
}
