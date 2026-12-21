import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Adw from "gi://Adw?version=1";
import GLib from "gi://GLib";
import { getMonitorMetrics } from "../service/geometry";
import { niri } from "../service/niri";
import { osd } from "../service/osd";
import { soundService } from "../service/sounds";
import { barState, createPillShadowWindow, applyPillSize, beginExpandedShadow, endExpandedShadow, attachPillAutoCollapse, AutoCollapseController, revealStagedContent, hideStagedContent, wrapInClipStage } from "../service/barState";
import { notificationService, FormattedNotification } from "../service/notifications";
import { privacyService } from "../service/privacy";
import { audioMixerState } from "./AudioMixer";
import { ensureClockTickerStarted, clockTime, clockFullDate, ClockTab } from "./clock/clockTime";
import { ClockHeader, ClockTabSwitcher } from "./clock/ClockHeader";
import { createCalendarTab } from "./clock/CalendarTab";
import { NotificationsTab } from "./clock/NotificationsTab";
import { PrivacyTab } from "./clock/PrivacyTab";
import { createNotificationBannerView } from "./clock/NotificationBanner";

export type { ClockTab } from "./clock/clockTime";

ensureClockTickerStarted();
const time = clockTime;
const fullDate = clockFullDate;
const notifCount = notificationService.notifCount;

export interface ClockController {
    toggle: (forceState?: boolean) => void;
    setTab: (tab: ClockTab) => void;
}

export const clockControllers = new Map<string, ClockController>();

const TAB_ORDER: ClockTab[] = ["notifications", "calendar", "privacy"];
let clockPrewarmSlot = 0;

export function ClockPill(gdkmonitor: Gdk.Monitor) {
    const { TOP, LEFT } = Astal.WindowAnchor;
    const metrics = getMonitorMetrics(gdkmonitor);
    const connector = gdkmonitor.connector || "";
    const isExpanded = Variable(false);
    const notifListMounted = Variable(false);
    const visibleNotifications = Variable.derive(
        [notifListMounted, notificationService.notifications],
        (mounted, list) => (mounted ? list : []),
    );
    const bannerNotif = Variable<FormattedNotification | null>(null);
    const currentTab = Variable<ClockTab>("calendar");
    const calendarCtrl = createCalendarTab(fullDate);

    // Staggered post-boot pre-warm so notification cards and calendar events
    // are already mounted before the first morph (zero mid-morph stutter).
    const clockPrewarmDelayMs = 320 + (clockPrewarmSlot++) * 140;
    GLib.timeout_add(GLib.PRIORITY_LOW, clockPrewarmDelayMs, () => {
        if (!notifListMounted.get()) {
            notifListMounted.set(true);
        }
        calendarCtrl.syncFromDiskIfChanged();
        return GLib.SOURCE_REMOVE;
    });

    let win: Astal.Window;
    let containerBox: Gtk.Box;
    let bannerContentBox: Gtk.Widget | null = null;
    let mainStack: Gtk.Stack;
    let tabStack: Gtk.Stack;
    let expandedBodyBox: Gtk.Box | null = null;
    let clockLabel: Gtk.Label | null = null;
    let idleAnim: Adw.SpringAnimation | null = null;
    let expandAnim: Adw.SpringAnimation | null = null;
    let bannerAnim: Adw.SpringAnimation | null = null;
    let bannerTimer: number | null = null;
    let bannerMeasureTimer: number | null = null;
    let bannerNotifId: number | null = null;
    let isBannerClosing = false;
    let lastFocusedWindowId: number | null = null;
    let autoCollapseCtrl: AutoCollapseController | null = null;
    let expandGeneration = 0;
    let bannerAnimGeneration = 0;

    function cancelBannerTimers() {
        if (bannerTimer) {
            GLib.source_remove(bannerTimer);
            bannerTimer = null;
        }
        if (bannerMeasureTimer) {
            GLib.source_remove(bannerMeasureTimer);
            bannerMeasureTimer = null;
        }
    }

    const springParams = new Adw.SpringParams(0.88, 1.0, 420);
    const springParamsClose = new Adw.SpringParams(1.0, 1.0, 750);

    function computeClockIdleWidth(): number {
        if (osd.active.get()) return 210;
        let textW = 46;
        if (clockLabel) {
            try {
                const layout = clockLabel.create_pango_layout(time.get() || "00:00");
                const [w] = layout.get_pixel_size();
                textW = w;
            } catch (_) {
                textW = Math.round((time.get() || "00:00").length * 8.0);
            }
        } else {
            textW = Math.round((time.get() || "00:00").length * 8.0);
        }

        const dotCount = (privacyService.sensorActive.get() ? 1 : 0) + (privacyService.screen.get() ? 1 : 0);
        const privacyW = dotCount > 0 ? 6 + dotCount * 7 + (dotCount - 1) * 4 : 0;

        const quiet = notificationService.quiet.get();
        const count = notifCount.get();
        if (quiet || count > 0) {
            const countStr = String(count);
            const badgeW = quiet || countStr.length <= 1 ? 24 : Math.max(24, countStr.length * 8 + 10);
            return Math.round(6 + badgeW + 6 + textW + privacyW + 14);
        }
        return Math.max(74, Math.round(textW + 28 + privacyW));
    }

    let currentIdleWidth = computeClockIdleWidth();
    const bannerWidth = metrics.targetBannerWidth;
    const maxBannerHeight = Math.min(420, Math.round(metrics.usableHeight * 0.4));
    const isNarrowBanner = bannerWidth < 420;
    const bannerSummaryLines = isNarrowBanner ? 2 : 1;
    const bannerBodyLines = isNarrowBanner ? 6 : 3;
    const bannerThumbSize = isNarrowBanner ? 72 : 100;

    function animateIdleWidth(targetW: number) {
        if (isExpanded.get() || bannerNotif.get() || bannerAnim) return;
        if (!containerBox) {
            currentIdleWidth = targetW;
            return;
        }
        const startW = containerBox.get_width() || currentIdleWidth;
        if (Math.abs(targetW - startW) < 2) return;

        if (idleAnim) {
            idleAnim.skip();
            idleAnim = null;
        }

        currentIdleWidth = targetW;
        if (!containerBox.get_mapped()) {
            applyPillSize(win, containerBox, targetW, 36);
            return;
        }

        const animTarget = Adw.CallbackAnimationTarget.new((progress: number) => {
            if (isExpanded.get() || bannerNotif.get()) return;
            const w = Math.max(36, Math.round(startW + (targetW - startW) * progress));
            applyPillSize(win, containerBox, w, 36);
        });

        idleAnim = new Adw.SpringAnimation({
            widget: containerBox,
            value_from: 0,
            value_to: 1,
            spring_params: springParams,
            target: animTarget,
        });

        idleAnim.connect("done", () => {
            idleAnim = null;
            if (!isExpanded.get() && !bannerNotif.get()) {
                applyPillSize(win, containerBox, currentIdleWidth, 36);
            }
        });

        idleAnim.play();
    }

    const setClockSideMargin = (expanded: boolean, padX: number) => {
        win?.set_margin_left(expanded ? Math.max(0, metrics.windowLeftMargin - padX) : metrics.windowLeftMargin);
    };

    function clearBanner() {
        cancelBannerTimers();
        isBannerClosing = false;
        bannerAnimGeneration++;
        if (bannerAnim) {
            const old = bannerAnim;
            bannerAnim = null;
            old.skip();
        }
        bannerNotif.set(null);
        bannerNotifId = null;
        bannerContentBox?.set_opacity(1);
        containerBox?.remove_css_class("clock-banner");
        if (!isExpanded.get()) {
            endExpandedShadow(
                win, containerBox,
                "astal-bar-clock", "astal-bar-expanded-clock",
                metrics.pillTopMargin, setClockSideMargin,
                currentIdleWidth, 36,
            );
        }
    }

    function animateBannerPill(
        targetW: number,
        targetH: number,
        withShadow = false,
        onComplete?: () => void,
    ) {
        if (!containerBox) return;
        const animGen = ++bannerAnimGeneration;
        if (idleAnim) {
            idleAnim.skip();
            idleAnim = null;
        }
        if (bannerAnim) {
            const old = bannerAnim;
            bannerAnim = null;
            old.skip();
        }
        if (withShadow) {
            beginExpandedShadow(win);
        }
        const finishClose = () => {
            onComplete?.();
            if (!withShadow && !isExpanded.get() && !bannerNotif.get()) {
                endExpandedShadow(
                    win, containerBox,
                    "astal-bar-clock", "astal-bar-expanded-clock",
                    metrics.pillTopMargin, setClockSideMargin,
                    targetW, targetH,
                );
            } else {
                applyPillSize(win, containerBox, targetW, targetH);
            }
        };
        if (!containerBox.get_mapped()) {
            finishClose();
            return;
        }
        const startW = containerBox.get_width() || currentIdleWidth;
        const startH = containerBox.get_height() || 36;
        let switchedToIdle = false;
        const animTarget = Adw.CallbackAnimationTarget.new((progress: number) => {
            if (animGen !== bannerAnimGeneration) return;
            const w = Math.max(36, Math.round(startW + (targetW - startW) * progress));
            const h = Math.max(36, Math.round(startH + (targetH - startH) * progress));
            applyPillSize(win, containerBox, w, h);
            if (!withShadow && onComplete) {
                if (progress < 0.92) {
                    bannerContentBox?.set_opacity(Math.max(0, 1 - progress / 0.85));
                } else if (!switchedToIdle) {
                    switchedToIdle = true;
                    onComplete();
                }
            }
        });
        bannerAnim = new Adw.SpringAnimation({
            widget: containerBox,
            value_from: 0,
            value_to: 1,
            spring_params: withShadow ? springParams : springParamsClose,
            target: animTarget,
        });
        bannerAnim.connect("done", () => {
            if (animGen !== bannerAnimGeneration) return;
            bannerAnim = null;
            if (!switchedToIdle) {
                switchedToIdle = true;
                onComplete?.();
            }
            if (!withShadow && !isExpanded.get() && !bannerNotif.get()) {
                endExpandedShadow(
                    win, containerBox,
                    "astal-bar-clock", "astal-bar-expanded-clock",
                    metrics.pillTopMargin, setClockSideMargin,
                    targetW, targetH,
                );
            } else {
                applyPillSize(win, containerBox, targetW, targetH);
            }
        });
        bannerAnim.play();
    }

    function measureBannerHeight(): number {
        if (!bannerContentBox) return 120;
        try {
            const forWidth = Math.max(200, bannerWidth);
            const measured = bannerContentBox.measure(Gtk.Orientation.VERTICAL, forWidth);
            const natural = Array.isArray(measured) ? measured[1] : 0;
            return Math.max(72, Math.min(maxBannerHeight, Math.round(natural || 120)));
        } catch (_) {
            return 120;
        }
    }

    function showBanner(notif: FormattedNotification) {
        if (isExpanded.get()) return;
        const state = barState.getPillState(connector).get();
        if (state !== "none" && state !== "clock") return;

        cancelBannerTimers();
        isBannerClosing = false;
        bannerAnimGeneration++;
        if (idleAnim) {
            idleAnim.skip();
            idleAnim = null;
        }
        if (bannerAnim) {
            const old = bannerAnim;
            bannerAnim = null;
            old.skip();
        }

        bannerNotif.set(notif);
        bannerNotifId = notif.id;
        bannerContentBox?.set_opacity(1);
        containerBox?.remove_css_class("clock-pill");
        containerBox?.remove_css_class("has-notif");
        containerBox?.add_css_class("clock-banner");
        mainStack?.set_visible_child_name("banner");

        bannerMeasureTimer = GLib.idle_add(GLib.PRIORITY_HIGH_IDLE, () => {
            bannerMeasureTimer = null;
            if (isExpanded.get() || isBannerClosing || bannerNotif.get()?.id !== notif.id) {
                return GLib.SOURCE_REMOVE;
            }
            animateBannerPill(bannerWidth, measureBannerHeight(), true);
            return GLib.SOURCE_REMOVE;
        });

        bannerTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 6500, () => {
            bannerTimer = null;
            hideBanner();
            return GLib.SOURCE_REMOVE;
        });
    }

    function hideBanner(animate = true) {
        cancelBannerTimers();
        if (!bannerNotif.get()) {
            bannerNotifId = null;
            isBannerClosing = false;
            containerBox?.remove_css_class("clock-banner");
            bannerContentBox?.set_opacity(1);
            return;
        }
        if (animate && isBannerClosing) {
            return;
        }

        bannerNotifId = null;
        if (isExpanded.get()) {
            isBannerClosing = false;
            bannerAnimGeneration++;
            bannerNotif.set(null);
            bannerContentBox?.set_opacity(1);
            containerBox?.remove_css_class("clock-banner");
            return;
        }

        const commitIdleView = () => {
            isBannerClosing = false;
            bannerNotif.set(null);
            bannerContentBox?.set_opacity(1);
            containerBox?.remove_css_class("clock-banner");
            if (isExpanded.get()) return;
            containerBox?.add_css_class("clock-pill");
            if (notificationService.quiet.get() || notifCount.get() > 0) {
                containerBox?.add_css_class("has-notif");
            }
            mainStack?.set_visible_child_name(osd.active.get() ? "osd" : "idle");
        };

        currentIdleWidth = computeClockIdleWidth();
        if (animate) {
            isBannerClosing = true;
            animateBannerPill(currentIdleWidth, 36, false, commitIdleView);
        } else {
            isBannerClosing = false;
            bannerAnimGeneration++;
            if (bannerAnim) {
                const old = bannerAnim;
                bannerAnim = null;
                old.skip();
            }
            commitIdleView();
            endExpandedShadow(
                win, containerBox,
                "astal-bar-clock", "astal-bar-expanded-clock",
                metrics.pillTopMargin, setClockSideMargin,
                currentIdleWidth, 36,
            );
        }
    }

    function toggleExpand(forceState?: boolean) {
        const next = typeof forceState === "boolean" ? forceState : !isExpanded.get();
        if (next === isExpanded.get()) return;

        soundService.play(next ? "pill_open" : "pill_close");
        autoCollapseCtrl?.onToggle(next);

        if (bannerNotif.get()) clearBanner();
        isExpanded.set(next);
        const gen = ++expandGeneration;

        if (idleAnim) {
            idleAnim.skip();
            idleAnim = null;
        }
        if (expandAnim) {
            expandAnim.skip();
            expandAnim = null;
        }

        if (!next) {
            currentIdleWidth = computeClockIdleWidth();
        }

        const targetW = next ? metrics.targetExpandedWidth : currentIdleWidth;
        const targetH = next ? metrics.targetExpandedHeight : 36;
        const startW = containerBox.get_width() || (next ? currentIdleWidth : metrics.targetExpandedWidth);
        const startH = containerBox.get_height() || (next ? 36 : metrics.targetExpandedHeight);

        if (next) {
            lastFocusedWindowId = niri.getFocusedWindowId();
            if (!notifListMounted.get()) notifListMounted.set(true);
            if (!calendarCtrl.isEventsLoaded()) calendarCtrl.syncFromDiskIfChanged();
            barState.requestExpand(connector, "clock");
            beginExpandedShadow(
                win, containerBox,
                "astal-bar-clock", "astal-bar-expanded-clock",
                metrics.pillTopMargin, setClockSideMargin,
            );
            containerBox.add_css_class("pill-expanded");
            containerBox.add_css_class("clock-expanded");
            containerBox.remove_css_class("pill");
            containerBox.remove_css_class("clock-pill");
            containerBox.remove_css_class("has-notif");
            containerBox.set_cursor_from_name("default");
            mainStack.set_transition_duration(220);
            mainStack.set_visible_child_name("expanded");
            const defaultTab = notifCount.get() > 0 ? "notifications" : "calendar";
            if (currentTab.get() !== defaultTab) {
                currentTab.set(defaultTab);
            }
            if (tabStack) tabStack.set_visible_child_name(defaultTab);
            revealStagedContent(expandedBodyBox);
            if (win) {
                win.set_keymode(Astal.Keymode.EXCLUSIVE);
            }
        } else {
            hideStagedContent(expandedBodyBox, true);
            barState.notifyClosed(connector, "clock");
            audioMixerState(connector).set(false);
            containerBox.remove_css_class("pill-expanded");
            containerBox.remove_css_class("clock-expanded");
            containerBox.add_css_class("pill");
            containerBox.add_css_class("clock-pill");
            if (notificationService.quiet.get() || notifCount.get() > 0) {
                containerBox.add_css_class("has-notif");
            }
            containerBox.set_cursor_from_name("pointer");
            mainStack.set_transition_duration(140);
            mainStack.set_visible_child_name(osd.active.get() ? "osd" : "idle");
            if (win) win.set_keymode(Astal.Keymode.NONE);
            niri.restoreFocusIfLost(
                lastFocusedWindowId,
                50,
                () => !isExpanded.get() && barState.getPillState(connector).get() === "none",
            );
        }

        const animTarget = Adw.CallbackAnimationTarget.new((progress: number) => {
            const w = Math.max(next ? 36 : currentIdleWidth, Math.round(startW + (targetW - startW) * progress));
            const h = Math.max(36, Math.round(startH + (targetH - startH) * progress));
            applyPillSize(win, containerBox, w, h);
        });

        const anim = new Adw.SpringAnimation({
            widget: containerBox,
            value_from: 0,
            value_to: 1,
            spring_params: next ? springParams : springParamsClose,
            target: animTarget,
        });
        expandAnim = anim;

        anim.connect("done", () => {
            if (expandAnim === anim) expandAnim = null;
            if (gen !== expandGeneration) return;
            if (!next) {
                if (win) win.set_keymode(Astal.Keymode.NONE);
                endExpandedShadow(
                    win, containerBox,
                    "astal-bar-clock", "astal-bar-expanded-clock",
                    metrics.pillTopMargin, setClockSideMargin,
                    currentIdleWidth, 36,
                );
                mainStack.set_visible_child_name(osd.active.get() ? "osd" : "idle");
                if (calendarCtrl.isDateSelected()) {
                    calendarCtrl.resetToToday();
                }
            } else {
                applyPillSize(win, containerBox, targetW, targetH);
                if (win) {
                    win.set_keymode(Astal.Keymode.EXCLUSIVE);
                }
                GLib.idle_add(GLib.PRIORITY_LOW, () => {
                    if (gen === expandGeneration && isExpanded.get()) {
                        calendarCtrl.syncFromDiskIfChanged();
                    }
                    return GLib.SOURCE_REMOVE;
                });
            }
        });

        anim.play();
    }

    const showIdleBadge = Variable.derive(
        [notifCount, notificationService.quiet],
        (count, quiet) => quiet || count > 0,
    );

    const syncIdleBadgeState = () => {
        if (!isExpanded.get() && !bannerNotif.get()) {
            if (showIdleBadge.get()) {
                containerBox?.add_css_class("has-notif");
            } else {
                containerBox?.remove_css_class("has-notif");
            }
            animateIdleWidth(computeClockIdleWidth());
        }
    };

    time.subscribe(() => {
        if (!isExpanded.get()) animateIdleWidth(computeClockIdleWidth());
    });
    notifCount.subscribe(syncIdleBadgeState);
    notificationService.quiet.subscribe((isQuiet) => {
        if (isQuiet && bannerNotif.get()) {
            hideBanner(false);
            return;
        }
        syncIdleBadgeState();
    });
    privacyService.sensorActive.subscribe(() => {
        if (!isExpanded.get()) animateIdleWidth(computeClockIdleWidth());
    });
    privacyService.screen.subscribe(() => {
        if (!isExpanded.get()) animateIdleWidth(computeClockIdleWidth());
    });

    osd.active.subscribe((isActive) => {
        if (isExpanded.get() || !mainStack) return;
        if (!isActive && bannerNotif.get()) return;
        if (isActive && bannerNotif.get()) hideBanner(false);
        mainStack.set_visible_child_name(isActive ? "osd" : "idle");
        animateIdleWidth(computeClockIdleWidth());
    });

    let knownPopups = new Map<number, FormattedNotification>(
        notificationService.popups.get().map((n) => [n.id, n]),
    );
    notificationService.popups.subscribe((list) => {
        const nextMap = new Map<number, FormattedNotification>();
        for (const n of list) nextMap.set(n.id, n);
        const newOrUpdated = list.find((n) => knownPopups.get(n.id) !== n);
        knownPopups = nextMap;
        if (newOrUpdated) {
            showBanner(newOrUpdated);
        }
    });

    notificationService.notifications.subscribe((list) => {
        if (bannerNotifId !== null && !list.some((n) => n.id === bannerNotifId)) {
            hideBanner();
        }
    });

    const pillState = barState.getPillState(connector);
    pillState.subscribe((state) => {
        if (state !== "none" && bannerNotif.get()) {
            hideBanner(false);
        }
    });

    function selectTab(tab: ClockTab) {
        currentTab.set(tab);
        if (tabStack) tabStack.set_visible_child_name(tab);
    }

    function stepTab(dir: 1 | -1) {
        const i = TAB_ORDER.indexOf(currentTab.get());
        selectTab(TAB_ORDER[(i + dir + TAB_ORDER.length) % TAB_ORDER.length]);
    }

    function closePill() {
        if (isExpanded.get()) {
            toggleExpand(false);
        }
    }
    barState.registerCloseHandler(connector, "clock", closePill);

    clockControllers.set(connector, {
        toggle: toggleExpand,
        setTab: selectTab,
    });

    return <window
        name="clock-pill"
        namespace="astal-bar-clock"
        setup={(self) => {
            win = self;
            createPillShadowWindow(self, gdkmonitor, TOP | LEFT, metrics.pillTopMargin, metrics.windowLeftMargin, 0);
            win.set_size_request(currentIdleWidth, 36);
            win.set_default_size(currentIdleWidth, 36);
            const keyCtrl = new Gtk.EventControllerKey();
            keyCtrl.set_propagation_phase(Gtk.PropagationPhase.CAPTURE);
            keyCtrl.connect("key-pressed", (_ctrl, keyval) => {
                if (!isExpanded.get()) return false;

                if (keyval === Gdk.KEY_Escape) {
                    toggleExpand();
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 60, () => {
                        if (win && !isExpanded.get()) {
                            win.set_keymode(Astal.Keymode.NONE);
                        }
                        return GLib.SOURCE_REMOVE;
                    });
                    return true;
                }
                if (keyval === Gdk.KEY_Tab || keyval === Gdk.KEY_ISO_Left_Tab) {
                    stepTab(keyval === Gdk.KEY_ISO_Left_Tab ? -1 : 1);
                    return true;
                }
                const focused = win?.get_focus();
                const inScaleOrCalendar = focused instanceof Gtk.Scale || focused instanceof Gtk.Calendar;
                if (!inScaleOrCalendar) {
                    if (keyval === Gdk.KEY_Left) {
                        stepTab(-1);
                        return true;
                    }
                    if (keyval === Gdk.KEY_Right) {
                        stepTab(1);
                        return true;
                    }
                }
                return false;
            });
            self.add_controller(keyCtrl);
            autoCollapseCtrl = attachPillAutoCollapse(
                self,
                isExpanded,
                () => {
                    if (isExpanded.get()) toggleExpand(false);
                },
                () => !audioMixerState(connector).get(),
            );
        }}
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.TOP}
        anchor={TOP | LEFT}
        margin_top={metrics.pillTopMargin}
        margin_left={metrics.windowLeftMargin}
        visible={bind(pillState).as((state) => {
            if (metrics.isSmallScreen && (state === "omni" || state === "apps")) {
                return false;
            }
            return true;
        })}
    >
        <box
            cssClasses={["pill", "clock-pill", (notificationService.quiet.get() || notifCount.get() > 0) ? "has-notif" : ""]}
            widthRequest={currentIdleWidth}
            heightRequest={36}
            overflow={Gtk.Overflow.HIDDEN}
            valign={Gtk.Align.START}
            setup={(self) => {
                containerBox = self;
                self.set_cursor_from_name("pointer");

                const click = new Gtk.GestureClick();
                click.connect("released", () => {
                    if (!isExpanded.get() && !bannerNotif.get()) {
                        toggleExpand(true);
                    }
                });
                self.add_controller(click);
            }}
        >
            <stack
                setup={(self) => { mainStack = self; }}
                vhomogeneous={false}
                hhomogeneous={false}
                interpolate_size={false}
                transition_type={Gtk.StackTransitionType.CROSSFADE}
                transition_duration={280}
                hexpand={true}
                vexpand={true}
            >
                <box
                    name="idle"
                    cssClasses={["clock-idle-content"]}
                    spacing={6}
                    valign={Gtk.Align.START}
                    halign={Gtk.Align.FILL}
                    hexpand={true}
                    vexpand={false}
                    tooltipText={bind(notificationService.quietPresentation).as((q) => q.pillTooltip)}
                >
                    <box
                        spacing={6}
                        valign={Gtk.Align.CENTER}
                        halign={bind(showIdleBadge).as((show) => show ? Gtk.Align.START : Gtk.Align.CENTER)}
                        hexpand={true}
                    >
                        <box
                            visible={bind(notificationService.quiet)}
                            cssClasses={["badge-notif"]}
                            widthRequest={24}
                            heightRequest={24}
                            valign={Gtk.Align.CENTER}
                            halign={Gtk.Align.CENTER}
                        >
                            <image
                                iconName="notifications-disabled-symbolic"
                                pixelSize={13}
                                valign={Gtk.Align.CENTER}
                                halign={Gtk.Align.CENTER}
                                hexpand={true}
                            />
                        </box>
                        <label
                            visible={bind(Variable.derive([notifCount, notificationService.quiet], (c, quiet) => !quiet && c > 0))}
                            label={bind(notifCount).as((c) => String(c))}
                            cssClasses={["badge-notif"]}
                            valign={Gtk.Align.CENTER}
                            halign={Gtk.Align.CENTER}
                            xalign={0.5}
                            yalign={0.5}
                        />
                        <label
                            setup={(self) => {
                                clockLabel = self;
                                GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                                    if (!isExpanded.get() && !osd.active.get() && !bannerNotif.get()) {
                                        currentIdleWidth = computeClockIdleWidth();
                                        applyPillSize(win, containerBox, currentIdleWidth, 36);
                                    }
                                    return GLib.SOURCE_REMOVE;
                                });
                            }}
                            label={bind(time)}
                            cssClasses={["clock-text"]}
                            valign={Gtk.Align.CENTER}
                            halign={Gtk.Align.CENTER}
                            xalign={0.5}
                        />
                        <box
                            visible={bind(privacyService.isAnyActive)}
                            spacing={4}
                            valign={Gtk.Align.CENTER}
                        >
                            <box
                                visible={bind(privacyService.sensorActive)}
                                cssClasses={["privacy-dot", "privacy-sensor"]}
                                tooltipText={bind(privacyService.sensorTooltip)}
                                valign={Gtk.Align.CENTER}
                            />
                            <box
                                visible={bind(privacyService.screen)}
                                cssClasses={["privacy-dot", "privacy-screen"]}
                                tooltipText={bind(privacyService.screenTooltip)}
                                valign={Gtk.Align.CENTER}
                            />
                        </box>
                    </box>
                </box>

                <box name="osd" cssClasses={["osd-box"]} spacing={8} valign={Gtk.Align.START}>
                    <label
                        label={bind(osd.icon)}
                        cssClasses={bind(osd.muted).as(m => m ? ["osd-icon-muted"] : ["osd-icon"])}
                        valign={Gtk.Align.CENTER}
                    />
                    <levelbar
                        cssClasses={bind(osd.muted).as(m => m ? ["osd-level-bar", "muted"] : ["osd-level-bar"])}
                        min_value={0}
                        max_value={1}
                        value={bind(osd.value)}
                        valign={Gtk.Align.CENTER}
                        setup={(self) => {
                            self.set_mode(Gtk.LevelBarMode.CONTINUOUS);
                        }}
                    />
                    <label
                        label={bind(osd.label)}
                        cssClasses={["osd-text"]}
                        valign={Gtk.Align.CENTER}
                    />
                </box>

                <box
                    name="expanded"
                    hexpand={true}
                    vexpand={true}
                    overflow={Gtk.Overflow.HIDDEN}
                    setup={(host) => {
                        const expandedContent = (
                            <box cssClasses={["clock-expanded-content"]} orientation={Gtk.Orientation.VERTICAL} spacing={12} hexpand={true} vexpand={true}>
                                <ClockHeader
                                    connector={connector}
                                    fullDate={fullDate}
                                    targetExpandedWidth={metrics.targetExpandedWidth}
                                    onClose={() => toggleExpand(false)}
                                />

                                <box
                                    setup={(self) => { expandedBodyBox = self; }}
                                    visible={true}
                                    cssClasses={["pill-content-stage"]}
                                    orientation={Gtk.Orientation.VERTICAL}
                                    spacing={12}
                                    vexpand={true}
                                >
                                    <ClockTabSwitcher
                                        currentTab={currentTab}
                                        notifCount={notifCount}
                                        onSelectTab={selectTab}
                                    />

                                    <stack
                                        setup={(self) => { tabStack = self; }}
                                        visible_child_name={bind(currentTab)}
                                        vexpand={true}
                                        transition_type={Gtk.StackTransitionType.CROSSFADE}
                                        transition_duration={250}
                                    >
                                        {calendarCtrl.view}
                                        <NotificationsTab notifCount={notifCount} visibleNotifications={visibleNotifications} />
                                        <PrivacyTab />
                                    </stack>
                                </box>
                            </box>
                        ) as unknown as Gtk.Widget;
                        host.append(wrapInClipStage(
                            expandedContent,
                            Math.max(240, metrics.targetExpandedWidth),
                            Math.max(200, metrics.targetExpandedHeight),
                        ));
                    }}
                />

                {createNotificationBannerView({
                    bannerNotif,
                    bannerSummaryLines,
                    bannerBodyLines,
                    bannerThumbSize,
                    onBannerContentBoxReady: (box) => { bannerContentBox = box; },
                    onHoverEnter: () => {
                        if (bannerTimer) {
                            GLib.source_remove(bannerTimer);
                            bannerTimer = null;
                        }
                    },
                    onHoverLeave: () => {
                        if (bannerNotif.get() && !isBannerClosing && bannerTimer === null) {
                            bannerTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 6500, () => {
                                bannerTimer = null;
                                hideBanner();
                                return GLib.SOURCE_REMOVE;
                            });
                        }
                    },
                    onHideBanner: () => hideBanner(),
                })}
            </stack>
        </box>
    </window>;
}
