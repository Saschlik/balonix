import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Pango from "gi://Pango";
import { formatEpochTime } from "./harnessClient";

export interface TransactionCardsProps {
    pendingIntent: Variable<any | null>;
    transactionCard: Variable<any | null>;
    diffExpanded: Variable<boolean>;
    txBusy: Variable<boolean>;
    onToggleDiff: () => void;
    onDiscard: () => void;
    onApply: () => void;
    onUndo: () => void;
}

export function TransactionCards({
    pendingIntent,
    transactionCard,
    diffExpanded,
    txBusy,
    onToggleDiff,
    onDiscard,
    onApply,
    onUndo,
}: TransactionCardsProps) {
    return <box orientation={Gtk.Orientation.VERTICAL} spacing={8}>
        <box
            orientation={Gtk.Orientation.VERTICAL}
            spacing={8}
            visible={bind(pendingIntent).as((p) => Boolean(p))}
            cssClasses={["tx-card"]}
        >
            {bind(pendingIntent).as((intent: any) => {
                if (!intent) return <box />;
                const valid = intent.valid !== false;
                const diffText = typeof intent.combined_diff === "string" ? intent.combined_diff : "";
                return <box orientation={Gtk.Orientation.VERTICAL} spacing={8}>
                    <box spacing={8} valign={Gtk.Align.CENTER}>
                        <label label="VORSCHAU · BTRFS SNAPSHOT" cssClasses={["tx-badge"]} />
                        <box hexpand={true} />
                        <label
                            label={valid ? "AST-Check OK" : "Syntax blockiert"}
                            cssClasses={valid ? ["tx-meta"] : ["tx-meta-error"]}
                        />
                    </box>
                    <label
                        label={intent.tldr_summary || "Änderungsvorschlag"}
                        cssClasses={["tx-summary"]}
                        wrap={true}
                        xalign={0}
                    />
                    <label
                        label={intent.disclaimer_text || ""}
                        cssClasses={["tx-subline"]}
                        wrap={true}
                        xalign={0}
                        visible={Boolean(intent.disclaimer_text)}
                    />
                    <box
                        cssClasses={["tx-diff-box"]}
                        visible={bind(diffExpanded).as((exp) => exp && diffText.length > 0)}
                    >
                        <label
                            label={diffText}
                            cssClasses={["tx-diff-label"]}
                            wrap={true}
                            selectable={true}
                            xalign={0}
                        />
                    </box>
                    <box spacing={8} valign={Gtk.Align.CENTER}>
                        <button
                            cssClasses={["tx-btn-secondary"]}
                            visible={diffText.length > 0}
                            onClicked={onToggleDiff}
                        >
                            <label label={bind(diffExpanded).as((exp) => exp ? "Diff ausblenden ▴" : "Diff anzeigen ▾")} />
                        </button>
                        <box hexpand={true} />
                        <button
                            cssClasses={["tx-btn-secondary"]}
                            onClicked={onDiscard}
                            sensitive={bind(txBusy).as((b) => !b)}
                        >
                            <label label="✕ Verwerfen" />
                        </button>
                        <button
                            cssClasses={["tx-btn-primary"]}
                            onClicked={onApply}
                            sensitive={bind(txBusy).as((b) => !b && valid)}
                            tooltipText={valid ? "Mit 0-Byte Btrfs-Undo-Snapshot ausführen" : "Wegen Syntaxfehler blockiert"}
                        >
                            <label label={bind(txBusy).as((b) => b ? "Wird ausgeführt…" : "✓ Ausführen")} />
                        </button>
                    </box>
                </box>;
            })}
        </box>

        <box
            orientation={Gtk.Orientation.VERTICAL}
            spacing={6}
            visible={bind(transactionCard).as((tx) => Boolean(tx))}
            cssClasses={bind(transactionCard).as((tx) =>
                tx?.status === "undone" ? ["tx-card", "tx-card-undone"] : ["tx-card"],
            )}
        >
            {bind(transactionCard).as((tx: any) => {
                if (!tx) return <box />;
                const isUndone = tx.status === "undone";
                const canUndo = !isUndone && Boolean(tx.reversible);
                const timeStr = formatEpochTime(isUndone ? (tx.undone_at_epoch || tx.timestamp_epoch) : tx.timestamp_epoch);
                const metaLine = timeStr ? `${tx.tx_id} · ${timeStr}` : (tx.tx_id || "tx");
                const filesCount = typeof tx.files_count === "number" ? tx.files_count : 1;
                const auditSubline = isUndone
                    ? `Vorheriger Dateizustand (${filesCount} Datei(en)) per Btrfs CoW wiederhergestellt`
                    : `Btrfs-Audit-Snapshot gespeichert · ${filesCount} Datei(en) · Umkehrbar`;

                return <box spacing={10} valign={Gtk.Align.CENTER}>
                    <box orientation={Gtk.Orientation.VERTICAL} spacing={3} hexpand={true}>
                        <box spacing={8} valign={Gtk.Align.CENTER}>
                            <label
                                label={isUndone ? "↺ Rückgängig gemacht" : "✓ Ausgeführt"}
                                cssClasses={isUndone ? ["tx-badge", "tx-badge-undone"] : ["tx-badge"]}
                            />
                            <label label={metaLine} cssClasses={["tx-meta"]} ellipsize={Pango.EllipsizeMode.END} />
                        </box>
                        <label
                            label={tx.summary || "System-Transaktion"}
                            cssClasses={["tx-summary"]}
                            wrap={true}
                            xalign={0}
                        />
                        <label
                            label={auditSubline}
                            cssClasses={["tx-subline"]}
                            wrap={true}
                            xalign={0}
                        />
                    </box>
                    <button
                        cssClasses={["tx-undo-btn"]}
                        valign={Gtk.Align.CENTER}
                        visible={canUndo}
                        sensitive={bind(txBusy).as((b) => !b)}
                        onClicked={onUndo}
                        tooltipText="Diese Änderung sofort per Btrfs-Snapshot rückgängig machen (Strg+Z)"
                    >
                        <label label={bind(txBusy).as((b) => b ? "…" : "↺ Rückgängig")} />
                    </button>
                </box>;
            })}
        </box>
    </box>;
}
