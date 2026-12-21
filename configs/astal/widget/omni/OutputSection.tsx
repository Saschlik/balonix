import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";
import Pango from "gi://Pango";
import { animateScramble, getMatugenAccentColor } from "../ScrambleText";
import { ArtifactList } from "./ArtifactList";
import { TransactionCards } from "./TransactionCards";

export interface OutputSectionProps {
    hasOutput: Variable<boolean>;
    outputStageRevealed: Variable<boolean>;
    userPrompt: Variable<string>;
    isLiveSearchActive: Variable<boolean>;
    isLoading: Variable<boolean>;
    statusTitle: Variable<string>;
    statusLatency: Variable<string>;
    statusStageTooltip: Variable<string>;
    isSpeaking: Variable<boolean>;
    copyFeedback: Variable<boolean>;
    baloResponse: Variable<string>;
    abChoices: Variable<any[]>;
    artifacts: Variable<any[]>;
    pendingIntent: Variable<any | null>;
    transactionCard: Variable<any | null>;
    diffExpanded: Variable<boolean>;
    txBusy: Variable<boolean>;
    sources: Variable<any[]>;
    onOutputSectionReady: (box: Gtk.Box) => void;
    onResponseLabelReady: (label: Gtk.Label) => void;
    onScrolledWindowReady: (win: Gtk.ScrolledWindow | null) => void;
    onEditPrompt: () => void;
    onToggleSpeak: () => void;
    onCopyResponse: () => void;
    onSelectAbChoice: (choice: any) => void;
    onOpenArtifact: (art: any) => void;
    onOpenArtifactFolder: (art: any) => void;
    onToggleDiff: () => void;
    onDiscardTx: () => void;
    onApplyTx: () => void;
    onUndoTx: () => void;
    onOpenSource: (url: string) => void;
}

export function OutputSection(props: OutputSectionProps) {
    const {
        hasOutput,
        outputStageRevealed,
        userPrompt,
        isLiveSearchActive,
        isLoading,
        statusTitle,
        statusLatency,
        statusStageTooltip,
        isSpeaking,
        copyFeedback,
        baloResponse,
        abChoices,
        artifacts,
        pendingIntent,
        transactionCard,
        diffExpanded,
        txBusy,
        sources,
    } = props;

    return <box
        setup={props.onOutputSectionReady}
        visible={Variable.derive([hasOutput, outputStageRevealed], (o, r) => o && r)()}
        cssClasses={["pill-content-stage"]}
        orientation={Gtk.Orientation.VERTICAL}
        spacing={10}
        hexpand={true}
        vexpand={true}
    >
        <box
            visible={Variable.derive([userPrompt, isLiveSearchActive], (p, live) => !live && p.trim().length > 0)()}
            cssClasses={["user-prompt-box"]}
            spacing={8}
            valign={Gtk.Align.CENTER}
        >
            <label label="›" cssClasses={["user-prompt-arrow"]} />
            <label label="Du:" cssClasses={["user-prompt-prefix"]} />
            <label
                label={bind(userPrompt)}
                cssClasses={["user-prompt-text"]}
                wrap={true}
                hexpand={true}
                xalign={0}
            />
            <button
                cssClasses={["user-prompt-edit-btn"]}
                onClicked={props.onEditPrompt}
                tooltipText="Prompt bearbeiten"
            >
                <label label="󰏫" />
            </button>
        </box>

        <box cssClasses={["omni-status-row"]} spacing={8} valign={Gtk.Align.CENTER}>
            <label
                label={bind(isLoading).as((l) => l ? "󰔟" : "󱐋")}
                cssClasses={bind(isLoading).as((l) => l ? ["omni-status-icon", "loading"] : ["omni-status-icon"])}
            />
            <label
                setup={(self) => {
                    const applyStatus = (st: string) => {
                        const text = st || "Antwort";
                        if (isLiveSearchActive.get()) {
                            const prevTimer = (self as any)._scrambleTimerId;
                            if (prevTimer) {
                                GLib.source_remove(prevTimer);
                                (self as any)._scrambleTimerId = null;
                            }
                            self.set_use_markup(false);
                            self.set_text(text);
                            (self as any)._prevTargetText = text;
                            return;
                        }
                        animateScramble(self, text, { scrambleColor: getMatugenAccentColor(), stepMs: 18, lockSpeed: 1.1 });
                    };
                    applyStatus(statusTitle.get());
                    statusTitle.subscribe(applyStatus);
                }}
                cssClasses={["omni-status-label"]}
                hexpand={true}
                xalign={0}
                ellipsize={Pango.EllipsizeMode.END}
            />
            <box hexpand={true} />
            <label
                visible={bind(statusLatency).as((s) => s.length > 0)}
                label={bind(statusLatency)}
                cssClasses={["omni-latency-chip"]}
                tooltipText={bind(statusStageTooltip)}
            />
            <button
                visible={Variable.derive([isLoading, baloResponse], (loading, resp) => !loading && resp.trim().length > 0)()}
                cssClasses={bind(isSpeaking).as((s) => s ? ["omni-copy-chip", "speaking"] : ["omni-copy-chip"])}
                onClicked={props.onToggleSpeak}
                tooltipText={bind(isSpeaking).as((s) => s ? "Vorlesen stoppen" : "Antwort lokal vorlesen (Piper TTS)")}
            >
                <box spacing={5} valign={Gtk.Align.CENTER}>
                    <label label={bind(isSpeaking).as((s) => s ? "󰓛" : "󰕾")} />
                    <label label={bind(isSpeaking).as((s) => s ? "Stopp" : "Vorlesen")} />
                </box>
            </button>
            <button
                visible={Variable.derive([isLoading, baloResponse], (loading, resp) => !loading && resp.trim().length > 0)()}
                cssClasses={bind(copyFeedback).as((c) => c ? ["omni-copy-chip", "copied"] : ["omni-copy-chip"])}
                onClicked={props.onCopyResponse}
                tooltipText="Antwort in die Zwischenablage kopieren"
            >
                <box spacing={5} valign={Gtk.Align.CENTER}>
                    <label label={bind(copyFeedback).as((c) => c ? "󰄬" : "󰆏")} />
                    <label label={bind(copyFeedback).as((c) => c ? "Kopiert" : "Kopieren")} />
                </box>
            </button>
        </box>

        <box
            orientation={Gtk.Orientation.VERTICAL}
            spacing={6}
            visible={bind(abChoices).as((list) => Boolean(list && list.length > 0))}
        >
            {bind(abChoices).as((list) => (list || []).map((choice: any) => (
                <button
                    cssClasses={["ab-choice-chip"]}
                    onClicked={() => props.onSelectAbChoice(choice)}
                    hexpand={true}
                >
                    <box spacing={8} valign={Gtk.Align.CENTER} hexpand={true}>
                        <label label={`[${choice?.slot || "A"}]`} cssClasses={["ab-choice-slot"]} />
                        <label
                            label={choice?.label || "Option"}
                            cssClasses={["ab-choice-label"]}
                            hexpand={true}
                            xalign={0}
                            ellipsize={Pango.EllipsizeMode.END}
                        />
                        <label label={choice?.slot === "B" ? "2 / →" : "1 / ←"} cssClasses={["ab-choice-hint"]} />
                    </box>
                </button>
            )))}
        </box>

        <Gtk.ScrolledWindow
            vexpand={true}
            hexpand={true}
            minContentHeight={0}
            propagateNaturalHeight={false}
            overflow={Gtk.Overflow.HIDDEN}
            hscrollbarPolicy={Gtk.PolicyType.NEVER}
            vscrollbarPolicy={Gtk.PolicyType.AUTOMATIC}
        >
            <box orientation={Gtk.Orientation.VERTICAL} spacing={8}>
                <label
                    setup={(self) => {
                        props.onResponseLabelReady(self);
                        self.set_use_markup(true);
                        GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                            props.onScrolledWindowReady((self.get_ancestor(Gtk.ScrolledWindow) as Gtk.ScrolledWindow) || null);
                            return GLib.SOURCE_REMOVE;
                        });
                    }}
                    useMarkup={true}
                    cssClasses={["omni-response-label"]}
                    wrap={true}
                    selectable={true}
                    xalign={0}
                    valign={Gtk.Align.START}
                    visible={Variable.derive([baloResponse, isLoading], (t, loading) => loading || Boolean(t && t.trim().length > 0))()}
                />

                <ArtifactList
                    artifacts={artifacts}
                    onOpenArtifact={props.onOpenArtifact}
                    onOpenArtifactFolder={props.onOpenArtifactFolder}
                />
            </box>
        </Gtk.ScrolledWindow>

        <TransactionCards
            pendingIntent={pendingIntent}
            transactionCard={transactionCard}
            diffExpanded={diffExpanded}
            txBusy={txBusy}
            onToggleDiff={props.onToggleDiff}
            onDiscard={props.onDiscardTx}
            onApply={props.onApplyTx}
            onUndo={props.onUndoTx}
        />

        <box
            cssClasses={["omni-source-bar"]}
            spacing={6}
            valign={Gtk.Align.CENTER}
            visible={bind(sources).as((l: any[]) => Boolean(l && l.length > 0))}
        >
            {bind(sources).as((list: any[]) =>
                (list || []).map((s: any) => (
                    <button
                        cssClasses={["omni-source-chip"]}
                        tooltipText={`${s.label || "Quelle"}${s.license ? " · " + s.license : ""}\n${s.url || ""}`}
                        onClicked={() => props.onOpenSource(s.url)}
                    >
                        <box spacing={6} valign={Gtk.Align.CENTER}>
                            <label label="󰂺" cssClasses={["omni-source-icon"]} />
                            <label
                                label={`${s.label || "Quelle"}${s.title ? " · " + s.title : ""}`}
                                cssClasses={["omni-source-label"]}
                                ellipsize={Pango.EllipsizeMode.END}
                            />
                            <label label="󰏌" cssClasses={["omni-source-open"]} />
                        </box>
                    </button>
                )),
            )}
        </box>

        <box cssClasses={["omni-footer"]} spacing={8} valign={Gtk.Align.CENTER}>
            <label label="Esc Schließen   ↵ Senden / Suchen" cssClasses={["omni-footer-hint"]} />
            <box hexpand={true} />
            <label
                label="Balo Brain (Gemma 4) • Perceptual Memory (EmbeddingGemma 2)"
                cssClasses={["omni-footer-engine"]}
                ellipsize={Pango.EllipsizeMode.END}
            />
        </box>
    </box>;
}
