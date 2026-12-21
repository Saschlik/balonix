import { Variable } from "astal";
import { Gtk } from "astal/gtk4";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { ORCHESTRATOR_BIN, SCRIPTS_DIR } from "../../service/paths";
import { soundService } from "../../service/sounds";
import { markdownToPango } from "../OmniFormatters";
import { getMatugenAccentColor, MatrixGhostController, startMatrixGhostStream } from "../ScrambleText";
import { SpringProfileName } from "../SpringMorph";
import { parseHarnessRouteResponse, queryHarnessSocketOrSubprocess } from "./harnessClient";

export interface SearchControllerDeps {
    isExpanded: Variable<boolean>;
    hasOutput: Variable<boolean>;
    isLiveSearchActive: Variable<boolean>;
    userPrompt: Variable<string>;
    statusTitle: Variable<string>;
    statusLatency: Variable<string>;
    statusStageTooltip: Variable<string>;
    baloResponse: Variable<string>;
    artifacts: Variable<any[]>;
    abChoices: Variable<any[]>;
    pendingIntent: Variable<any | null>;
    transactionCard: Variable<any | null>;
    diffExpanded: Variable<boolean>;
    txBusy: Variable<boolean>;
    sources: Variable<any[]>;
    isLoading: Variable<boolean>;
    logoSpin: Variable<boolean>;
    getContainerBox: () => Gtk.Box | null;
    getOutputSectionBox: () => Gtk.Box | null;
    getResponseLabel: () => Gtk.Label | null;
    getCurrentTargetH: () => number;
    getLastUserEditMs: () => number;
    getLastPromptWasVoice: () => boolean;
    clearLastPromptWasVoice: () => void;
    cancelPendingOutputReveal: () => void;
    clearOutputState: () => void;
    expandForOutput: (h?: number) => void;
    animateCardHeight: (targetH: number, onDone?: () => void, profile?: SpringProfileName) => void;
    computeNeededOutputHeight: (text: string, arts: any[]) => number;
    remeasureAfterLayout: (text: string, arts: any[]) => void;
    stopSpeakProcess: () => void;
    speakTextWithVoice: (rawText: string, ifAuto: boolean) => void;
}

export function createOmniSearchController(deps: SearchControllerDeps) {
    let isLiveSearchPreview = false;
    let liveSearchDebounceTimer: number | null = null;
    let liveSearchCollapseTimer: number | null = null;
    let liveSearchProc: Gio.Subprocess | null = null;
    let liveSearchCancel: Gio.Cancellable | null = null;
    let suppressLiveSearch = false;
    let stagePollId: number | null = null;
    let ghostController: MatrixGhostController | null = null;

    function cancelSearches() {
        if (liveSearchCollapseTimer) {
            GLib.source_remove(liveSearchCollapseTimer);
            liveSearchCollapseTimer = null;
        }
        if (liveSearchDebounceTimer) {
            GLib.source_remove(liveSearchDebounceTimer);
            liveSearchDebounceTimer = null;
        }
        if (liveSearchCancel) {
            try { liveSearchCancel.cancel(); } catch (_) {}
            liveSearchCancel = null;
        }
        if (liveSearchProc) {
            try { liveSearchProc.force_exit(); } catch (_) {}
            liveSearchProc = null;
        }
        if (stagePollId) {
            GLib.source_remove(stagePollId);
            stagePollId = null;
        }
        ghostController?.stop();
        ghostController = null;
        isLiveSearchPreview = false;
    }

    function cancelCollapseTimer() {
        if (liveSearchCollapseTimer) {
            GLib.source_remove(liveSearchCollapseTimer);
            liveSearchCollapseTimer = null;
        }
    }

    function cancelDebounceTimer() {
        if (liveSearchDebounceTimer) {
            GLib.source_remove(liveSearchDebounceTimer);
            liveSearchDebounceTimer = null;
        }
    }

    function scheduleLiveSearchDebounced(txt: string) {
        cancelDebounceTimer();
        liveSearchDebounceTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 140, () => {
            liveSearchDebounceTimer = null;
            executeLiveSearch(txt);
            return GLib.SOURCE_REMOVE;
        });
    }

    function executeLiveSearch(query: string) {
        const q = query.trim();
        if (q.length < 2) return;
        isLiveSearchPreview = true;
        deps.isLiveSearchActive.set(true);
        deps.userPrompt.set(q);

        if (liveSearchCancel) {
            try { liveSearchCancel.cancel(); } catch (_) {}
            liveSearchCancel = null;
        }
        if (liveSearchProc) {
            try { liveSearchProc.force_exit(); } catch (_) {}
            liveSearchProc = null;
        }

        const orchBin = `${ORCHESTRATOR_BIN}`;
        const bridgePath = `${SCRIPTS_DIR}/launcher/launcher_bridge.py`;
        const hasOrch = GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE);
        const cmd = hasOrch
            ? [orchBin, "harness", "live-search", q]
            : ["python3", bridgePath, "search", q];

        const cancel = new Gio.Cancellable();
        liveSearchCancel = cancel;

        queryHarnessSocketOrSubprocess(
            "live-search",
            q,
            cmd,
            hasOrch,
            cancel,
            (proc) => { liveSearchProc = proc; },
            (stdout, _err) => {
                if (!isLiveSearchPreview || cancel.is_cancelled() || deps.isLoading.get()) return;
                try {
                    if (stdout && stdout.trim().length > 0) {
                        const parsed = JSON.parse(stdout.trim());
                        const arts = Array.isArray(parsed.artifacts) ? parsed.artifacts : [];

                        if (arts.length > 0) {
                            cancelCollapseTimer();
                            deps.pendingIntent.set(null);
                            deps.transactionCard.set(null);
                            deps.diffExpanded.set(false);
                            deps.sources.set([]);
                            deps.statusTitle.set(`${arts.length} Datei-Treffer im Index`);
                            deps.statusLatency.set("");
                            deps.statusStageTooltip.set(parsed.stage_name || "Stufe 1: Perzeptueller Index");
                            deps.baloResponse.set("");
                            const respLbl = deps.getResponseLabel();
                            if (respLbl) {
                                respLbl.set_use_markup(false);
                                respLbl.set_text("");
                            }
                            deps.artifacts.set(arts);
                            const neededH = deps.computeNeededOutputHeight("", arts);
                            const curTargetH = deps.getCurrentTargetH();
                            const sinceEditMs = GLib.get_monotonic_time() / 1000 - deps.getLastUserEditMs();
                            if (deps.hasOutput.get() && neededH < curTargetH && sinceEditMs < 550) {
                                liveSearchCollapseTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 280, () => {
                                    liveSearchCollapseTimer = null;
                                    if (deps.isExpanded.get() && isLiveSearchPreview && !deps.isLoading.get() && deps.artifacts.get().length > 0) {
                                        deps.expandForOutput(deps.computeNeededOutputHeight("", deps.artifacts.get()));
                                    }
                                    return GLib.SOURCE_REMOVE;
                                });
                            } else {
                                deps.expandForOutput(neededH);
                            }
                        } else if (deps.hasOutput.get() && !deps.isLoading.get()) {
                            cancelCollapseTimer();
                            liveSearchCollapseTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 260, () => {
                                liveSearchCollapseTimer = null;
                                if (!deps.isExpanded.get() || !isLiveSearchPreview || deps.isLoading.get()) return GLib.SOURCE_REMOVE;
                                deps.getOutputSectionBox()?.remove_css_class("revealed");
                                deps.animateCardHeight(52, () => {
                                    if (!deps.isExpanded.get() || deps.isLoading.get()) return;
                                    deps.clearOutputState();
                                    const box = deps.getContainerBox();
                                    box?.remove_css_class("omni-expanded-card");
                                    box?.add_css_class("omni-prompt-pill");
                                }, "close");
                                return GLib.SOURCE_REMOVE;
                            });
                        }
                    }
                } catch (_) {}
            },
        );
    }

    function askBalo(query: string, overrideCmd?: string[]) {
        if (!query.trim()) return;
        const q = query.trim();
        cancelSearches();
        deps.isLiveSearchActive.set(false);
        deps.stopSpeakProcess();
        deps.userPrompt.set(q);
        deps.isLoading.set(true);
        deps.logoSpin.set(true);
        deps.statusTitle.set("Analysiere…");
        deps.statusLatency.set("");
        deps.statusStageTooltip.set("");
        deps.baloResponse.set("");
        deps.artifacts.set([]);
        deps.abChoices.set([]);
        deps.sources.set([]);
        deps.pendingIntent.set(null);
        deps.transactionCard.set(null);
        deps.diffExpanded.set(false);
        deps.txBusy.set(false);
        deps.expandForOutput(deps.computeNeededOutputHeight("", []));

        const matugenAccent = getMatugenAccentColor();
        const respLbl = deps.getResponseLabel();
        if (respLbl) {
            ghostController = startMatrixGhostStream(respLbl, markdownToPango, matugenAccent);
        } else {
            GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                const lbl = deps.getResponseLabel();
                if (lbl && !ghostController) {
                    ghostController = startMatrixGhostStream(lbl, markdownToPango, matugenAccent);
                }
                return GLib.SOURCE_REMOVE;
            });
        }

        const orchBin = `${ORCHESTRATOR_BIN}`;
        const bridgePath = `${SCRIPTS_DIR}/launcher/launcher_bridge.py`;

        try {
            const hasOrch = GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE);
            const cmd = overrideCmd ?? (hasOrch
                ? [orchBin, "harness", "route", q]
                : ["python3", bridgePath, "search", q]);

            const stageFile = `${GLib.get_home_dir()}/.local/share/balonix/state/harness_stage.json`;
            const requestStartedAt = Math.floor(Date.now() / 1000);
            let lastStageLabel = "";
            stagePollId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 120, () => {
                if (!deps.isLoading.get()) {
                    stagePollId = null;
                    return GLib.SOURCE_REMOVE;
                }
                try {
                    const [ok, contents] = GLib.file_get_contents(stageFile);
                    if (ok && contents) {
                        const snap = JSON.parse(new TextDecoder().decode(contents));
                        if (
                            snap &&
                            typeof snap.ts === "number" &&
                            snap.ts >= requestStartedAt - 1 &&
                            typeof snap.label === "string" &&
                            snap.label.length > 0 &&
                            snap.label !== lastStageLabel
                        ) {
                            lastStageLabel = snap.label;
                            deps.statusTitle.set(snap.label);
                            ghostController?.setStage(snap.label);
                        }
                    }
                } catch (_) {}
                return GLib.SOURCE_CONTINUE;
            });

            queryHarnessSocketOrSubprocess(
                "route",
                q,
                cmd,
                !overrideCmd && hasOrch,
                null,
                (_proc) => {},
                (stdout, err) => {
                    if (stagePollId) {
                        GLib.source_remove(stagePollId);
                        stagePollId = null;
                    }
                    const parsedRes = parseHarnessRouteResponse(stdout, err);
                    deps.statusTitle.set(parsedRes.title);
                    deps.statusLatency.set(parsedRes.latency);
                    deps.statusStageTooltip.set(parsedRes.tooltip);
                    deps.abChoices.set(parsedRes.abChoices);
                    deps.sources.set(parsedRes.sources);
                    deps.pendingIntent.set(parsedRes.pendingIntent);
                    deps.transactionCard.set(parsedRes.transactionCard);
                    deps.diffExpanded.set(false);

                    deps.animateCardHeight(deps.computeNeededOutputHeight(parsedRes.text, parsedRes.artifacts));

                    if (ghostController) {
                        ghostController.streamResponse(parsedRes.text, () => {
                            deps.isLoading.set(false);
                            deps.logoSpin.set(false);
                            deps.baloResponse.set(parsedRes.text);
                            if (parsedRes.artifacts.length > 0) {
                                deps.artifacts.set(parsedRes.artifacts);
                            }
                            deps.animateCardHeight(deps.computeNeededOutputHeight(parsedRes.text, parsedRes.artifacts));
                            deps.remeasureAfterLayout(parsedRes.text, parsedRes.artifacts);
                            if (deps.getLastPromptWasVoice()) {
                                deps.clearLastPromptWasVoice();
                                deps.speakTextWithVoice(parsedRes.text, true);
                            } else if (parsedRes.text.trim().length > 0) {
                                soundService.play("balo_done", 0.85);
                            }
                        });
                    } else {
                        deps.isLoading.set(false);
                        deps.logoSpin.set(false);
                        deps.baloResponse.set(parsedRes.text);
                        if (parsedRes.text.trim().length > 0 && !deps.getLastPromptWasVoice()) {
                            soundService.play("balo_done", 0.85);
                        }
                        const lbl = deps.getResponseLabel();
                        if (lbl) {
                            try {
                                lbl.set_markup(markdownToPango(parsedRes.text));
                            } catch (_) {
                                lbl.set_text(parsedRes.text);
                            }
                        }
                        if (parsedRes.artifacts.length > 0) {
                            deps.artifacts.set(parsedRes.artifacts);
                        }
                        deps.animateCardHeight(deps.computeNeededOutputHeight(parsedRes.text, parsedRes.artifacts));
                        deps.remeasureAfterLayout(parsedRes.text, parsedRes.artifacts);
                        if (deps.getLastPromptWasVoice()) {
                            deps.clearLastPromptWasVoice();
                            deps.speakTextWithVoice(parsedRes.text, true);
                        }
                    }
                },
            );
        } catch (e: any) {
            if (stagePollId) {
                GLib.source_remove(stagePollId);
                stagePollId = null;
            }
            deps.statusTitle.set("Fehler");
            const errText = `Fehler beim Starten: ${e.message}`;
            deps.animateCardHeight(deps.computeNeededOutputHeight(errText, []));
            if (ghostController) {
                ghostController.streamResponse(errText, () => {
                    deps.isLoading.set(false);
                    deps.logoSpin.set(false);
                    deps.baloResponse.set(errText);
                });
            } else {
                deps.isLoading.set(false);
                deps.logoSpin.set(false);
                deps.baloResponse.set(errText);
                const lbl = deps.getResponseLabel();
                if (lbl) lbl.set_text(errText);
            }
        }
    }

    function selectAbChoice(choice: any) {
        if (!choice) return;
        const q = deps.userPrompt.get() || "";
        const orchBin = `${ORCHESTRATOR_BIN}`;
        deps.abChoices.set([]);
        if (!GLib.file_test(orchBin, GLib.FileTest.IS_EXECUTABLE)) {
            askBalo(q);
            return;
        }
        askBalo(q, [
            orchBin, "harness", "record-ab",
            q,
            choice.talent_id || "",
            choice.label || "",
            choice.execute_query || q,
        ]);
    }

    return {
        isLiveSearchPreviewActive: () => isLiveSearchPreview,
        setLiveSearchPreview: (v: boolean) => { isLiveSearchPreview = v; },
        isLiveSearchSuppressed: () => suppressLiveSearch,
        setLiveSearchSuppressed: (v: boolean) => { suppressLiveSearch = v; },
        cancelSearches,
        cancelCollapseTimer,
        cancelDebounceTimer,
        scheduleLiveSearchDebounced,
        askBalo,
        selectAbChoice,
    };
}
