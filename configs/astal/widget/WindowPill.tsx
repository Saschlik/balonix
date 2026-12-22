import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import { niri } from "../service/niri";
import GLib from "gi://GLib";
import { getMonitorMetrics } from "../service/geometry";
import { barState, createPillShadowWindow, applyPillSize, beginExpandedShadow, endExpandedShadow, attachPillAutoCollapse, AutoCollapseController, wrapInClipStage, revealStagedContent, hideStagedContent } from "../service/barState";
import { markdownToPango } from "./OmniFormatters";
import { attachPillInteractionControllers } from "./windowPillControllers";
import { SpringMorphController, SpringProfileName } from "./SpringMorph";
import { soundService } from "../service/sounds";
import { createVoiceController } from "./omni/voiceActions";
import { createTransactionController } from "./omni/transactionActions";
import { IdleBar } from "./omni/IdleBar";
import { PromptRow } from "./omni/PromptRow";
import { OutputSection } from "./omni/OutputSection";
import { createOmniSearchController } from "./omni/searchController";
import {
    OMNI_IDLE_HEIGHT,
    OMNI_HOVER_HEIGHT,
    computeOmniIdleWidth,
    computeOmniHoverWidth,
    computeNeededOmniHeight,
    openArtifactItem,
    openArtifactFolderItem,
    scrollOutputWindow,
    copyResponseWithAttribution,
    openExternalUrl,
} from "./omni/omniHelpers";

export const windowControllers = new Map<string, () => void>();
export const windowAskHandlers = new Map<string, (q: string) => void>();
export const windowResetHandlers = new Map<string, () => void>();
export const omniExpandedMonitors = new Map<string, Variable<boolean>>();

export function WindowPill(gdkmonitor: Gdk.Monitor) {
    const { TOP } = Astal.WindowAnchor;
    const connector = gdkmonitor.connector || "";
    const metrics = getMonitorMetrics(gdkmonitor);
    const windowState = niri.getWindowState(connector);
    const isExpanded = Variable(false);
    omniExpandedMonitors.set(connector, isExpanded);
    const hasOutput = Variable(false);
    const hasPromptText = Variable(false);
    const isLiveSearchActive = Variable(false);
    const userPrompt = Variable<string>("");
    const statusTitle = Variable<string>("Antwort");
    const statusLatency = Variable<string>("");
    const statusStageTooltip = Variable<string>("");
    const baloResponse = Variable<string>("");
    const artifacts = Variable<any[]>([]);
    const isLoading = Variable(false);
    const logoSpin = Variable(false);
    const copyFeedback = Variable(false);
    const abChoices = Variable<any[]>([]);
    const pendingIntent = Variable<any | null>(null);
    const transactionCard = Variable<any | null>(null);
    const diffExpanded = Variable<boolean>(false);
    const txBusy = Variable<boolean>(false);
    const sources = Variable<any[]>([]);
    const isRecording = Variable(false);
    const isSpeaking = Variable(false);
    let lastPromptWasVoice = false;

    let win: Astal.Window;
    let containerBox: Gtk.Box;
    let stack: Gtk.Stack;
    let promptEntry: Gtk.Entry;
    let lastFocusedWindowId: number | null = null;
    let titleLabel: Gtk.Label | null = null;
    let responseLabel: Gtk.Label | null = null;
    let scrolledWindow: Gtk.ScrolledWindow | null = null;
    let outputSectionBox: Gtk.Box | null = null;
    let omniContentBox: Gtk.Box | null = null;
    const outputStageRevealed = Variable(true);
    let outputRevealPending = false;
    let outputRevealFallbackTimer: number | null = null;

    function cancelPendingOutputReveal() {
        outputRevealPending = false;
        if (outputRevealFallbackTimer) {
            GLib.source_remove(outputRevealFallbackTimer);
            outputRevealFallbackTimer = null;
        }
    }

    function commitOutputReveal() {
        if (!outputRevealPending) return;
        cancelPendingOutputReveal();
        if (!isExpanded.get() || !hasOutput.get()) return;
        outputStageRevealed.set(true);
        GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            if (isExpanded.get() && hasOutput.get() && outputStageRevealed.get()) {
                outputSectionBox?.add_css_class("revealed");
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    let morph: SpringMorphController | null = null;
    let animGeneration = 0;
    let remeasureTimer: number | null = null;
    let sessionExpiryTimer: number | null = null;
    let autoCollapseCtrl: AutoCollapseController | null = null;
    let lastUserEditMs = 0;

    let controlsStageBox: Gtk.Box | null = null;
    let controlsHostBox: Gtk.Box | null = null;
    let hoverMotion: Gtk.EventControllerMotion | null = null;
    let isPointerInside = false;
    let isHoverExpanded = false;
    let isClosingFromOmni = false;
    let lastPressInsideMs = 0;
    let hoverOpenTimer: number | null = null;
    let hoverCloseTimer: number | null = null;
    let postCloseHoverTimer: number | null = null;

    const HOVER_OPEN_DELAY_MS = 70;
    const HOVER_CLOSE_DELAY_MS = 110;
    const POST_CLOSE_HOVER_CHECK_MS = 90;

    let currentIdleWidth = computeOmniIdleWidth(windowState.get(), null);

    function hasPointerOverPill(): boolean {
        return Boolean(hoverMotion?.contains_pointer);
    }

    function cancelHoverTimers() {
        if (hoverOpenTimer !== null) {
            GLib.source_remove(hoverOpenTimer);
            hoverOpenTimer = null;
        }
        if (hoverCloseTimer !== null) {
            GLib.source_remove(hoverCloseTimer);
            hoverCloseTimer = null;
        }
        if (postCloseHoverTimer !== null) {
            GLib.source_remove(postCloseHoverTimer);
            postCloseHoverTimer = null;
        }
    }

    function setControlsInteractive(enabled: boolean) {
        controlsHostBox?.set_can_target(enabled);
        controlsStageBox?.set_can_target(enabled);
    }

    function setHoverControlsState(open: boolean, animate = true) {
        const allowOpen = open && !isExpanded.get() && !isClosingFromOmni && Boolean(windowState.get()?.hasWindow);
        if (allowOpen === isHoverExpanded) {
            if (animate && !isExpanded.get() && !isClosingFromOmni) {
                syncIdleGeometry(windowState.get());
            }
            return;
        }

        isHoverExpanded = allowOpen;
        if (allowOpen) {
            containerBox?.add_css_class("idle-controls-open");
        } else {
            containerBox?.remove_css_class("idle-controls-open");
        }
        setControlsInteractive(allowOpen);

        if (animate && !isExpanded.get() && !isClosingFromOmni) {
            const ws = windowState.get();
            const idleW = computeOmniIdleWidth(ws, titleLabel);
            currentIdleWidth = idleW;
            const targetW = allowOpen ? computeOmniHoverWidth(idleW, true) : idleW;
            const targetH = allowOpen ? OMNI_HOVER_HEIGHT : OMNI_IDLE_HEIGHT;
            morph?.morphTo(targetW, targetH, allowOpen ? "expand" : "close");
        }
    }

    function syncIdleGeometry(ws: any) {
        currentIdleWidth = computeOmniIdleWidth(ws, titleLabel);
        if (!ws?.hasWindow && isHoverExpanded) {
            cancelHoverTimers();
            setHoverControlsState(false, !isExpanded.get() && !isClosingFromOmni);
            return;
        }
        if (isExpanded.get() || isClosingFromOmni || !morph) return;
        const hasWin = Boolean(ws?.hasWindow);
        const targetW = isHoverExpanded ? computeOmniHoverWidth(currentIdleWidth, hasWin) : currentIdleWidth;
        const targetH = isHoverExpanded ? OMNI_HOVER_HEIGHT : OMNI_IDLE_HEIGHT;
        if (Math.abs(targetW - morph.currentTargetW) < 2 && Math.abs(targetH - morph.currentTargetH) < 2 && !morph.isRunning) {
            return;
        }
        morph.morphTo(targetW, targetH, "idle");
    }

    function scheduleHoverOpen() {
        if (hoverCloseTimer !== null) {
            GLib.source_remove(hoverCloseTimer);
            hoverCloseTimer = null;
        }
        if (isExpanded.get() || isClosingFromOmni || isHoverExpanded || !windowState.get()?.hasWindow) return;
        if (hoverOpenTimer !== null) return;
        hoverOpenTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOVER_OPEN_DELAY_MS, () => {
            hoverOpenTimer = null;
            if (!isExpanded.get() && !isClosingFromOmni && isPointerInside && hasPointerOverPill() && Boolean(windowState.get()?.hasWindow)) {
                setHoverControlsState(true, true);
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    function scheduleHoverClose(delayMs = HOVER_CLOSE_DELAY_MS) {
        if (hoverOpenTimer !== null) {
            GLib.source_remove(hoverOpenTimer);
            hoverOpenTimer = null;
        }
        if (hoverCloseTimer !== null) {
            GLib.source_remove(hoverCloseTimer);
            hoverCloseTimer = null;
        }
        if (!isHoverExpanded) return;
        hoverCloseTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
            hoverCloseTimer = null;
            if (isExpanded.get() || isClosingFromOmni) return GLib.SOURCE_REMOVE;
            if (isPointerInside || hasPointerOverPill()) {
                isPointerInside = hasPointerOverPill();
                return GLib.SOURCE_REMOVE;
            }
            isPointerInside = false;
            setHoverControlsState(false, true);
            return GLib.SOURCE_REMOVE;
        });
    }

    function computeNeededOutputHeight(
        responseText: string,
        artifactList: any[] = [],
        usableWidthOverride?: number,
    ): number {
        return computeNeededOmniHeight({
            responseText,
            artifactList,
            usableWidthOverride,
            targetExpandedHeight: metrics.targetExpandedHeight,
            targetExpandedWidth: metrics.targetExpandedWidth,
            isLiveSearch: isLiveSearchActive.get(),
            promptText: userPrompt.get() || "",
            responseLabel,
            isLoading: isLoading.get(),
            abCount: abChoices.get().length,
            sourcesCount: sources.get().length,
            hasPendingIntent: Boolean(pendingIntent.get()),
            diffExpanded: diffExpanded.get(),
            hasTransactionCard: Boolean(transactionCard.get()),
        });
    }

    function animateCardHeight(
        targetH: number,
        onDone?: () => void,
        profile: SpringProfileName = "resize",
    ) {
        if (!isExpanded.get()) {
            onDone?.();
            return;
        }
        const gen = ++animGeneration;
        const targetW = metrics.targetExpandedWidth;
        const clampedTargetH = Math.max(52, Math.min(metrics.targetExpandedHeight, Math.round(targetH)));

        if (!morph) {
            applyPillSize(win, containerBox, targetW, clampedTargetH);
            if (outputRevealPending) commitOutputReveal();
            onDone?.();
            return;
        }

        morph.morphTo(targetW, clampedTargetH, profile, {
            onProgress: (p) => {
                if (outputRevealPending && p >= 0.24) commitOutputReveal();
            },
            onSettled: () => {
                if (outputRevealPending) commitOutputReveal();
                if (gen !== animGeneration || !isExpanded.get()) return;
                onDone?.();
            },
        });
    }

    function remeasureAfterLayout(responseText: string, artifactList: any[] = []) {
        if (remeasureTimer) {
            GLib.source_remove(remeasureTimer);
            remeasureTimer = null;
        }
        searchCtrl.cancelCollapseTimer();
        remeasureTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
            remeasureTimer = null;
            if (!isExpanded.get() || !responseLabel) return GLib.SOURCE_REMOVE;
            const wid = responseLabel.get_allocated_width();
            if (wid > 50) {
                const needed = computeNeededOutputHeight(responseText, artifactList, wid);
                const curTarget = morph ? morph.currentTargetH : (containerBox?.get_height() || 52);
                if (Math.abs(needed - curTarget) > 6) {
                    animateCardHeight(needed, undefined, "resize");
                }
            }
            return GLib.SOURCE_REMOVE;
        });
    }

    function focusPromptEntry() {
        if (!promptEntry) return;
        const pos = promptEntry.get_position();
        promptEntry.grab_focus();
        promptEntry.select_region(pos, pos);
    }

    function clearOutputState() {
        cancelPendingOutputReveal();
        searchCtrl.setLiveSearchPreview(false);
        isLiveSearchActive.set(false);
        isLoading.set(false);
        logoSpin.set(false);
        hasOutput.set(false);
        userPrompt.set("");
        baloResponse.set("");
        artifacts.set([]);
        abChoices.set([]);
        sources.set([]);
        pendingIntent.set(null);
        transactionCard.set(null);
        diffExpanded.set(false);
        txBusy.set(false);
        statusTitle.set("Antwort");
        statusLatency.set("");
        statusStageTooltip.set("");
        copyFeedback.set(false);
        if (responseLabel) {
            responseLabel.set_use_markup(false);
            responseLabel.set_text("");
        }
    }

    function hasActiveChatState(): boolean {
        const entryText = promptEntry ? promptEntry.get_text().trim() : "";
        return (
            hasOutput.get() ||
            isLoading.get() ||
            isLiveSearchActive.get() ||
            hasPromptText.get() ||
            entryText.length > 0 ||
            userPrompt.get().trim().length > 0 ||
            baloResponse.get().trim().length > 0 ||
            artifacts.get().length > 0 ||
            abChoices.get().length > 0 ||
            sources.get().length > 0 ||
            pendingIntent.get() !== null ||
            transactionCard.get() !== null ||
            containerBox?.has_css_class("omni-expanded-card") === true
        );
    }

    function resetAi(animate = true): boolean {
        if (!hasActiveChatState()) {
            if (sessionExpiryTimer) {
                GLib.source_remove(sessionExpiryTimer);
                sessionExpiryTimer = null;
            }
            if (remeasureTimer) {
                GLib.source_remove(remeasureTimer);
                remeasureTimer = null;
            }
            if (isExpanded.get()) focusPromptEntry();
            return false;
        }

        if (sessionExpiryTimer) {
            GLib.source_remove(sessionExpiryTimer);
            sessionExpiryTimer = null;
        }
        if (remeasureTimer) {
            GLib.source_remove(remeasureTimer);
            remeasureTimer = null;
        }
        searchCtrl.cancelSearches();
        isLoading.set(false);

        if (promptEntry) {
            searchCtrl.setLiveSearchSuppressed(true);
            promptEntry.set_text("");
            searchCtrl.setLiveSearchSuppressed(false);
            hasPromptText.set(false);
        }

        if (isExpanded.get() && hasOutput.get() && animate) {
            cancelPendingOutputReveal();
            outputSectionBox?.remove_css_class("revealed");
            const gen = ++animGeneration;
            morph?.morphTo(metrics.targetExpandedWidth, 52, "close", {
                onSettled: () => {
                    if (gen !== animGeneration) return;
                    clearOutputState();
                    containerBox.remove_css_class("omni-expanded-card");
                    containerBox.add_css_class("omni-prompt-pill");
                    if (isExpanded.get()) focusPromptEntry();
                },
            });
            return true;
        }

        clearOutputState();
        if (isExpanded.get()) {
            containerBox.remove_css_class("omni-expanded-card");
            containerBox.add_css_class("omni-prompt-pill");
            focusPromptEntry();
            if (animate) {
                animateCardHeight(52, undefined, "close");
            } else {
                morph?.snap(metrics.targetExpandedWidth, 52);
            }
        }
        return true;
    }

    function expandForOutput(initialHeight = 260) {
        if (!isExpanded.get()) return;
        const wasAlreadyOpen = hasOutput.get();
        if (!wasAlreadyOpen) {
            outputSectionBox?.remove_css_class("revealed");
            outputStageRevealed.set(true);
            hasOutput.set(true);
            containerBox.remove_css_class("omni-prompt-pill");
            containerBox.add_css_class("omni-expanded-card");

            ++animGeneration;
            cancelPendingOutputReveal();
            outputRevealPending = true;
            outputRevealFallbackTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 45, () => {
                outputRevealFallbackTimer = null;
                commitOutputReveal();
                return GLib.SOURCE_REMOVE;
            });

            const clampedH = Math.max(52, Math.min(metrics.targetExpandedHeight, Math.round(initialHeight)));
            morph?.morphTo(metrics.targetExpandedWidth, clampedH, "expand", {
                onProgress: (p) => {
                    if (outputRevealPending && p >= 0.24) commitOutputReveal();
                },
                onSettled: () => {
                    commitOutputReveal();
                },
            });
        } else {
            cancelPendingOutputReveal();
            outputStageRevealed.set(true);
            outputSectionBox?.add_css_class("revealed");
            animateCardHeight(initialHeight, undefined, "resize");
        }
    }

    const voiceCtrl = createVoiceController({
        isRecording,
        isSpeaking,
        isLoading,
        statusTitle,
        baloResponse,
        getPromptEntry: () => promptEntry || null,
        onVoiceTranscript: (text) => {
            lastPromptWasVoice = true;
            searchCtrl.askBalo(text);
        },
    });

    const searchCtrl = createOmniSearchController({
        isExpanded,
        hasOutput,
        isLiveSearchActive,
        userPrompt,
        statusTitle,
        statusLatency,
        statusStageTooltip,
        baloResponse,
        artifacts,
        abChoices,
        pendingIntent,
        transactionCard,
        diffExpanded,
        txBusy,
        sources,
        isLoading,
        logoSpin,
        getContainerBox: () => containerBox || null,
        getOutputSectionBox: () => outputSectionBox,
        getResponseLabel: () => responseLabel,
        getCurrentTargetH: () => morph?.currentTargetH ?? 52,
        getLastUserEditMs: () => lastUserEditMs,
        getLastPromptWasVoice: () => lastPromptWasVoice,
        clearLastPromptWasVoice: () => { lastPromptWasVoice = false; },
        cancelPendingOutputReveal,
        clearOutputState,
        expandForOutput,
        animateCardHeight,
        computeNeededOutputHeight,
        remeasureAfterLayout,
        stopSpeakProcess: voiceCtrl.stopSpeakProcess,
        speakTextWithVoice: voiceCtrl.speakTextWithVoice,
    });

    function toggleOmni() {
        const next = !isExpanded.get();
        isExpanded.set(next);
        soundService.play(next ? "pill_open" : "pill_close");
        autoCollapseCtrl?.onToggle(next);

        if (remeasureTimer) {
            GLib.source_remove(remeasureTimer);
            remeasureTimer = null;
        }
        searchCtrl.cancelCollapseTimer();

        const gen = ++animGeneration;
        const idleW = computeOmniIdleWidth(windowState.get(), titleLabel);
        currentIdleWidth = idleW;

        const shouldShowOutput =
            hasOutput.get() &&
            (
                isLoading.get() ||
                baloResponse.get().trim().length > 0 ||
                artifacts.get().length > 0 ||
                pendingIntent.get() !== null ||
                transactionCard.get() !== null
            );

        const targetW = next ? metrics.targetExpandedWidth : idleW;
        const targetH = next
            ? (shouldShowOutput ? computeNeededOutputHeight(baloResponse.get(), artifacts.get()) : 52)
            : OMNI_IDLE_HEIGHT;

        if (next) {
            cancelHoverTimers();
            isClosingFromOmni = false;
            setHoverControlsState(false, false);

            lastFocusedWindowId = niri.getFocusedWindowId();
            if (sessionExpiryTimer) {
                GLib.source_remove(sessionExpiryTimer);
                sessionExpiryTimer = null;
            }
            outputStageRevealed.set(true);
            outputSectionBox?.add_css_class("revealed");

            barState.requestExpand(connector, "omni");
            beginExpandedShadow(win, containerBox);

            containerBox.remove_css_class("pill");
            if (shouldShowOutput) {
                containerBox.remove_css_class("omni-prompt-pill");
                containerBox.add_css_class("omni-expanded-card");
            } else {
                containerBox.remove_css_class("omni-expanded-card");
                containerBox.add_css_class("omni-prompt-pill");
            }

            stack.set_visible_child_name("omni");
            revealStagedContent(omniContentBox);
            if (win) win.set_keymode(Astal.Keymode.EXCLUSIVE);
            focusPromptEntry();

            morph?.morphTo(targetW, targetH, "expand", {
                onSettled: () => {
                    if (gen !== animGeneration || !isExpanded.get()) return;
                    if (!promptEntry?.has_focus) {
                        win?.set_keymode(Astal.Keymode.EXCLUSIVE);
                        focusPromptEntry();
                    }
                },
            });
        } else {
            cancelHoverTimers();
            isClosingFromOmni = true;
            setHoverControlsState(false, false);

            if (win) win.set_keymode(Astal.Keymode.NONE);
            endExpandedShadow(win);
            barState.notifyClosed(connector, "omni");

            cancelPendingOutputReveal();
            outputSectionBox?.remove_css_class("revealed");
            hideStagedContent(omniContentBox, true);

            niri.restoreFocusIfLost(
                lastFocusedWindowId,
                50,
                () => !isExpanded.get() && barState.getPillState(connector).get() === "none",
            );

            let switchedToIdle = false;
            const wasTall = (morph ? morph.height : (containerBox?.get_height() || 52)) > 70;
            const switchThreshold = wasTall ? 0.56 : 0.32;

            const switchToIdle = () => {
                if (switchedToIdle || gen !== animGeneration || isExpanded.get()) return;
                switchedToIdle = true;
                containerBox.remove_css_class("omni-prompt-pill");
                containerBox.remove_css_class("omni-expanded-card");
                containerBox.add_css_class("pill");
                stack.set_visible_child_name("idle");
            };

            morph?.morphTo(targetW, targetH, "close", {
                onProgress: (p, _w, curH) => {
                    if (!switchedToIdle && (p >= switchThreshold || (!wasTall && p >= 0.30) || curH <= 56)) {
                        switchToIdle();
                    }
                },
                onSettled: () => {
                    if (gen !== animGeneration || isExpanded.get()) return;
                    isClosingFromOmni = false;
                    switchToIdle();
                    postCloseHoverTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, POST_CLOSE_HOVER_CHECK_MS, () => {
                        postCloseHoverTimer = null;
                        if (
                            !isExpanded.get() &&
                            !isClosingFromOmni &&
                            isPointerInside &&
                            hasPointerOverPill() &&
                            Boolean(windowState.get()?.hasWindow)
                        ) {
                            setHoverControlsState(true, true);
                        }
                        return GLib.SOURCE_REMOVE;
                    });
                },
            });

            if (sessionExpiryTimer) GLib.source_remove(sessionExpiryTimer);
            sessionExpiryTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 5 * 60 * 1000, () => {
                sessionExpiryTimer = null;
                if (!isExpanded.get()) resetAi(false);
                return GLib.SOURCE_REMOVE;
            });
        }
    }

    function refreshOutputTextAndHeight(newText: string) {
        baloResponse.set(newText);
        if (responseLabel) {
            try {
                responseLabel.set_markup(markdownToPango(newText));
            } catch (_) {
                responseLabel.set_text(newText);
            }
        }
        const arts = artifacts.get();
        animateCardHeight(computeNeededOutputHeight(newText, arts));
        remeasureAfterLayout(newText, arts);
    }

    const txCtrl = createTransactionController({
        pendingIntent,
        transactionCard,
        diffExpanded,
        txBusy,
        logoSpin,
        statusTitle,
        baloResponse,
        userPrompt,
        artifacts,
        computeNeededOutputHeight,
        animateCardHeight,
        refreshOutputTextAndHeight,
    });

    const pillState = barState.getPillState(connector);

    barState.registerCloseHandler(connector, "omni", () => {
        if (isExpanded.get()) toggleOmni();
    });
    windowControllers.set(connector, toggleOmni);
    windowResetHandlers.set(connector, () => { resetAi(true); });
    windowAskHandlers.set(connector, (q: string) => {
        if (!isExpanded.get()) toggleOmni();
        GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            if (isExpanded.get()) searchCtrl.askBalo(q);
            return GLib.SOURCE_REMOVE;
        });
    });

    function submitCurrentPrompt(text: string) {
        if (text) {
            searchCtrl.setLiveSearchSuppressed(true);
            promptEntry?.set_text("");
            searchCtrl.setLiveSearchSuppressed(false);
            hasPromptText.set(false);
            lastPromptWasVoice = false;
            searchCtrl.askBalo(text);
        } else if (searchCtrl.isLiveSearchPreviewActive() && artifacts.get().length > 0) {
            openArtifactItem(artifacts.get()[0], toggleOmni);
        }
    }

    return <window
        name={`window-pill-${gdkmonitor.connector}`}
        namespace="astal-bar-right"
        setup={(self) => {
            win = self;
            createPillShadowWindow(self, gdkmonitor, TOP, metrics.pillTopMargin);
            win.set_size_request(currentIdleWidth, 36);
            win.set_default_size(currentIdleWidth, 36);
            attachPillInteractionControllers({
                self,
                isExpanded,
                hasOutput,
                toggleOmni,
                getScrolledWindow: () => scrolledWindow,
                connector: gdkmonitor.connector,
                cancelHoverTimers,
                scheduleHoverOpen,
                scheduleHoverClose,
                hasPointerOverPill,
                hoverCloseDelayMs: HOVER_CLOSE_DELAY_MS,
                getHoverCloseTimer: () => hoverCloseTimer,
                setHoverCloseTimer: (timer) => { hoverCloseTimer = timer; },
                getLastPressInsideMs: () => lastPressInsideMs,
                setLastPressInsideMs: (ms) => { lastPressInsideMs = ms; },
                setPointerInside: (inside) => { isPointerInside = inside; },
                setHoverMotion: (controller) => { hoverMotion = controller; },
            });

            autoCollapseCtrl = attachPillAutoCollapse(
                self,
                isExpanded,
                () => {
                    if (isExpanded.get()) toggleOmni();
                },
                () =>
                    !isLoading.get() &&
                    !isRecording.get() &&
                    !txBusy.get() &&
                    !hasPromptText.get() &&
                    (GLib.get_monotonic_time() / 1000 - lastUserEditMs) > 2500,
            );
        }}
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.TOP}
        anchor={TOP}
        margin_top={metrics.pillTopMargin}
        visible={bind(pillState).as((state) => {
            if (metrics.isSmallScreen && (state === "clock" || state === "apps")) {
                return false;
            }
            return true;
        })}
    >
        <box
            cssClasses={["pill"]}
            widthRequest={currentIdleWidth}
            heightRequest={36}
            valign={Gtk.Align.START}
            setup={(self) => {
                containerBox = self;
                self.set_overflow(Gtk.Overflow.HIDDEN);
                morph = new SpringMorphController({
                    widget: self,
                    initialW: currentIdleWidth,
                    initialH: OMNI_IDLE_HEIGHT,
                    minW: 72,
                    minH: OMNI_IDLE_HEIGHT,
                    symmetricCenter: true,
                    apply: (w, h) => applyPillSize(win, containerBox, w, h),
                });

                const isInsideWindowControl = (target: Gtk.Widget | null): boolean => {
                    let cur: Gtk.Widget | null = target;
                    while (cur && cur !== containerBox) {
                        if (cur.has_css_class("btn-ctrl")) return true;
                        cur = cur.get_parent();
                    }
                    return false;
                };

                let pressedOnControl = false;
                const idleClick = new Gtk.GestureClick();
                idleClick.set_button(Gdk.BUTTON_PRIMARY);
                idleClick.connect("pressed", (_g, _n, x, y) => {
                    if (isExpanded.get()) return;
                    pressedOnControl = isInsideWindowControl(containerBox.pick(x, y, Gtk.PickFlags.DEFAULT));
                });
                idleClick.connect("released", (_g, _n, x, y) => {
                    if (isExpanded.get()) {
                        pressedOnControl = false;
                        return;
                    }
                    const wasControl = pressedOnControl;
                    pressedOnControl = false;
                    if (wasControl) return;
                    if (x < 0 || y < 0 || x > containerBox.get_width() || y > containerBox.get_height()) {
                        return;
                    }
                    if (isInsideWindowControl(containerBox.pick(x, y, Gtk.PickFlags.DEFAULT))) {
                        return;
                    }
                    toggleOmni();
                });
                self.add_controller(idleClick);
            }}
        >
            <stack
                setup={(self) => { stack = self; }}
                hexpand={true}
                vexpand={true}
                vhomogeneous={false}
                hhomogeneous={false}
                interpolate_size={false}
                transition_type={Gtk.StackTransitionType.NONE}
                transition_duration={0}
            >
                <IdleBar
                    windowState={windowState}
                    onTitleLabelReady={(lbl) => { titleLabel = lbl; }}
                    onTitleChanged={(ws) => syncIdleGeometry(ws)}
                    onControlsBoxReady={(stage, host) => {
                        controlsStageBox = stage;
                        controlsHostBox = host;
                    }}
                />

                <box
                    name="omni"
                    hexpand={true}
                    vexpand={true}
                    overflow={Gtk.Overflow.HIDDEN}
                    setup={(host) => {
                        const omniContent = (
                            <box
                                setup={(self) => { omniContentBox = self; }}
                                cssClasses={["pill-content-stage"]}
                                orientation={Gtk.Orientation.VERTICAL}
                                spacing={6}
                                hexpand={true}
                                vexpand={true}
                            >
                                <PromptRow
                                    logoSpin={logoSpin}
                                    hasPromptText={hasPromptText}
                                    isRecording={isRecording}
                                    onResetAi={() => resetAi(true)}
                                    onEntryReady={(e) => { promptEntry = e; }}
                                    onEntryKeyPressed={(self, keyval, state) => {
                                        if (keyval === Gdk.KEY_Escape) {
                                            toggleOmni();
                                            return true;
                                        }
                                        lastUserEditMs = GLib.get_monotonic_time() / 1000;
                                        if (abChoices.get().length >= 2 && self.get_text().trim().length === 0) {
                                            if (keyval === Gdk.KEY_1 || keyval === Gdk.KEY_Left) {
                                                searchCtrl.selectAbChoice(abChoices.get()[0]);
                                                return true;
                                            }
                                            if (keyval === Gdk.KEY_2 || keyval === Gdk.KEY_Right) {
                                                searchCtrl.selectAbChoice(abChoices.get()[1]);
                                                return true;
                                            }
                                        }
                                        if (isExpanded.get() && hasOutput.get()) {
                                            if (keyval === Gdk.KEY_Page_Down) {
                                                scrollOutputWindow(scrolledWindow, true, true);
                                                return true;
                                            }
                                            if (keyval === Gdk.KEY_Page_Up) {
                                                scrollOutputWindow(scrolledWindow, false, true);
                                                return true;
                                            }
                                            if (keyval === Gdk.KEY_Down) {
                                                const text = self.get_text() || "";
                                                const pos = self.get_position() || 0;
                                                if (pos >= text.length || (state & (Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.CONTROL_MASK))) {
                                                    scrollOutputWindow(scrolledWindow, true, false);
                                                    return true;
                                                }
                                            }
                                            if (keyval === Gdk.KEY_Up) {
                                                const pos = self.get_position() || 0;
                                                if (pos === 0 || (state & (Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.CONTROL_MASK))) {
                                                    scrollOutputWindow(scrolledWindow, false, false);
                                                    return true;
                                                }
                                            }
                                        }
                                        return false;
                                    }}
                                    onEntryTextChanged={(self) => {
                                        const txt = self.get_text().trim();
                                        hasPromptText.set(txt.length > 0);
                                        if (searchCtrl.isLiveSearchSuppressed()) return;
                                        lastUserEditMs = GLib.get_monotonic_time() / 1000;
                                        searchCtrl.cancelDebounceTimer();
                                        searchCtrl.cancelCollapseTimer();
                                        if (txt.length >= 2) {
                                            searchCtrl.scheduleLiveSearchDebounced(txt);
                                        } else if (searchCtrl.isLiveSearchPreviewActive() && !isLoading.get()) {
                                            cancelPendingOutputReveal();
                                            outputSectionBox?.remove_css_class("revealed");
                                            animateCardHeight(52, () => {
                                                clearOutputState();
                                                containerBox.remove_css_class("omni-expanded-card");
                                                containerBox.add_css_class("omni-prompt-pill");
                                            }, "close");
                                        }
                                    }}
                                    onEntryActivated={(self) => submitCurrentPrompt(self.get_text().trim())}
                                    onSendClicked={() => submitCurrentPrompt(promptEntry?.get_text().trim() || "")}
                                    onToggleVoice={voiceCtrl.toggleVoiceRecording}
                                    onToggleOmni={toggleOmni}
                                />

                                <OutputSection
                                    hasOutput={hasOutput}
                                    outputStageRevealed={outputStageRevealed}
                                    userPrompt={userPrompt}
                                    isLiveSearchActive={isLiveSearchActive}
                                    isLoading={isLoading}
                                    statusTitle={statusTitle}
                                    statusLatency={statusLatency}
                                    statusStageTooltip={statusStageTooltip}
                                    isSpeaking={isSpeaking}
                                    copyFeedback={copyFeedback}
                                    baloResponse={baloResponse}
                                    abChoices={abChoices}
                                    artifacts={artifacts}
                                    pendingIntent={pendingIntent}
                                    transactionCard={transactionCard}
                                    diffExpanded={diffExpanded}
                                    txBusy={txBusy}
                                    sources={sources}
                                    onOutputSectionReady={(b) => { outputSectionBox = b; }}
                                    onResponseLabelReady={(l) => { responseLabel = l; }}
                                    onScrolledWindowReady={(w) => { scrolledWindow = w; }}
                                    onEditPrompt={() => {
                                        const q = userPrompt.get();
                                        if (q && promptEntry) {
                                            promptEntry.set_text(q);
                                            promptEntry.grab_focus();
                                        }
                                    }}
                                    onToggleSpeak={voiceCtrl.toggleSpeakResponse}
                                    onCopyResponse={() => copyResponseWithAttribution(baloResponse.get(), sources.get(), copyFeedback)}
                                    onSelectAbChoice={searchCtrl.selectAbChoice}
                                    onOpenArtifact={(art) => openArtifactItem(art, toggleOmni)}
                                    onOpenArtifactFolder={(art) => openArtifactFolderItem(art, toggleOmni)}
                                    onToggleDiff={txCtrl.toggleTransactionDiff}
                                    onDiscardTx={txCtrl.discardPendingIntent}
                                    onApplyTx={txCtrl.applyPendingIntent}
                                    onUndoTx={txCtrl.triggerTransactionUndo}
                                    onOpenSource={openExternalUrl}
                                />
                            </box>
                        ) as unknown as Gtk.Widget;
                        host.append(wrapInClipStage(
                            omniContent,
                            Math.max(300, metrics.targetExpandedWidth - 22),
                            0,
                        ));
                    }}
                />
            </stack>
        </box>
    </window>;
}
