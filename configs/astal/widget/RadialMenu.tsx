import { Astal, Gtk, Gdk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";
import Gio from "gi://Gio";
import { notificationService } from "../service/notifications";
import { REPO_DIR, SCRIPTS_DIR, CONFIGS_DIR } from "../service/paths";
import { soundService } from "../service/sounds";
import { MAX_SLICES, paginateSlices, petalIndexAt } from "../lib/radialMath";
import { SPRING_PROFILES, createScalarSpring, stepScalarSpring } from "./SpringMorph";
import { LIVE_REFRESH_ACTIONS } from "./radial/types";
import type { RadialCategory, RadialSliceItem } from "./radial/types";
import { invalidateThemeCache } from "./radial/theme";
import { buildRadialCategories } from "./radial/categories";
import { executeRadialAction } from "./radial/actions";
import { drawRadialWheel } from "./radial/renderer";

export type { RadialCategory, RadialSliceItem };

export const radialControllers = new Map<string, () => void>();

export function toggleRadialOnMonitor(mon: Gdk.Monitor | string) {
    const conn = typeof mon === "string" ? mon : (mon.connector || "");
    const fn = radialControllers.get(conn) || radialControllers.values().next().value;
    fn?.();
}

export function RadialMenu(gdkmonitor: Gdk.Monitor) {
    const { TOP, BOTTOM, LEFT, RIGHT } = Astal.WindowAnchor;
    const isOpen = Variable(false);
    const currentLevel = Variable<"root" | "sub" | "subsub">("root");
    const selectedCategoryIndex = Variable(-1);
    const selectedSubItemIndex = Variable(-1);
    const hoveredIndex = Variable(-1);
    const pageIndex = Variable(0);

    // Live-Statuswerte (Lazy Loaded beim Öffnen & nach Aktionen)
    const wifiStatus = Variable("Aus");
    const wifiEnabled = Variable(false);
    const bluetoothStatus = Variable("Aus");
    const bluetoothEnabled = Variable(false);
    const vpnActive = Variable(false);
    const nightlightActive = Variable(false);
    const nightlightTemp = Variable(4500);
    const caffeineActive = Variable(false);
    const dndActive = notificationService.dnd;

    const themeMode = Variable("dark");
    const matugenScheme = Variable("scheme-tonal-spot");
    const monitorScale = Variable(1.0);
    const monitorTransform = Variable("Normal");
    const blurEnabled = Variable(true);
    const shadowsEnabled = Variable(true);
    const animEnabled = Variable(true);
    const focusRingEnabled = Variable(false);

    const audioOutDesc = Variable("Ausgang");
    const audioInDesc = Variable("Mikrofon");
    const clickclickActive = Variable(false);
    const clickclickPreset = Variable("balonix_cream");
    const clickclickMice = Variable(true);
    const clickclickEvents = Variable(true);
    const tabletMouseMode = Variable(false);

    let win: Astal.Window;
    let drawingArea: Gtk.DrawingArea;

    // ── Animation (Unified BalonixOS FrameClock Springs — retargetable, per-sector hover) ──
    const windowShown = Variable(false);
    const openSpring = createScalarSpring(0, "expand");
    const levelSpring = createScalarSpring(1, "resize");
    const hoverSprings = Array.from({ length: MAX_SLICES }, () => createScalarSpring(0, "hover"));
    let levelAnimDir = 1;   // +1 = tiefer, -1 = zurück

    let tickId: number | null = null;
    let tickHost: Gtk.Widget | null = null;
    let lastFrameTimeUs = 0;

    function stopTick() {
        if (tickId !== null && tickHost) {
            try {
                tickHost.remove_tick_callback(tickId);
            } catch (_) {}
        }
        tickId = null;
        tickHost = null;
        lastFrameTimeUs = 0;
    }

    function resetHoverSprings() {
        for (const hs of hoverSprings) {
            hs.value = 0;
            hs.velocity = 0;
            hs.target = 0;
            hs.startValue = 0;
        }
    }

    function finalizeCloseIfSettled() {
        if (!isOpen.get() && openSpring.target === 0 && openSpring.value <= 0.002) {
            windowShown.set(false);
            currentLevel.set("root");
            selectedCategoryIndex.set(-1);
            selectedSubItemIndex.set(-1);
            pageIndex.set(0);
            hoveredIndex.set(-1);
            resetHoverSprings();
        }
    }

    function ensureTick() {
        if (tickId !== null) return;
        const host = (drawingArea as Gtk.Widget) || (win as unknown as Gtk.Widget);
        if (!host) return;
        if (!host.get_mapped()) {
            // If opening (window just became visible), wait for the `map` signal
            // so the spring plays smoothly from 0 -> 1 on frame 1.
            if (isOpen.get()) return;
            openSpring.value = openSpring.target;
            openSpring.velocity = 0;
            levelSpring.value = levelSpring.target;
            levelSpring.velocity = 0;
            for (const hs of hoverSprings) {
                hs.value = hs.target;
                hs.velocity = 0;
            }
            finalizeCloseIfSettled();
            drawingArea?.queue_draw();
            return;
        }
        tickHost = host;
        lastFrameTimeUs = 0;
        tickId = host.add_tick_callback((_w, frameClock) => {
            const nowUs = frameClock ? frameClock.get_frame_time() : 0;
            let dt = 1 / 60;
            if (lastFrameTimeUs > 0 && nowUs > lastFrameTimeUs) {
                dt = Math.min(1 / 30, Math.max(1 / 240, (nowUs - lastFrameTimeUs) / 1_000_000));
            }
            lastFrameTimeUs = nowUs;

            let active = false;
            if (stepScalarSpring(openSpring, dt)) active = true;
            if (stepScalarSpring(levelSpring, dt)) active = true;
            for (const hs of hoverSprings) {
                if (stepScalarSpring(hs, dt, 0.002, 0.01)) active = true;
            }

            drawingArea?.queue_draw();

            if (!active) {
                tickId = null;
                tickHost = null;
                lastFrameTimeUs = 0;
                finalizeCloseIfSettled();
                return GLib.SOURCE_REMOVE;
            }
            return GLib.SOURCE_CONTINUE;
        });
        host.queue_draw();
    }

    function startOpenAnim(opening: boolean) {
        openSpring.startValue = openSpring.value;
        openSpring.target = opening ? 1 : 0;
        openSpring.profile = SPRING_PROFILES[opening ? "expand" : "close"];
        ensureTick();
    }

    function startLevelAnim(dir: number) {
        levelAnimDir = dir;
        levelSpring.value = 0;
        levelSpring.velocity = 0;
        levelSpring.startValue = 0;
        levelSpring.target = 1;
        levelSpring.profile = SPRING_PROFILES.resize;
        resetHoverSprings();
        ensureTick();
    }

    function setHoverTarget(nextIdx: number) {
        if (hoveredIndex.get() === nextIdx) return;
        hoveredIndex.set(nextIdx);
        for (let i = 0; i < hoverSprings.length; i++) {
            const hs = hoverSprings[i];
            hs.startValue = hs.value;
            hs.target = i === nextIdx ? 1 : 0;
            hs.profile = SPRING_PROFILES.hover;
        }
        ensureTick();
    }

    function querySystemStatus() {
        try {
            const statusScript = `${SCRIPTS_DIR}/desktop_apps/radial_status_query.py`;
            const proc = Gio.Subprocess.new(
                ["python3", statusScript, REPO_DIR, CONFIGS_DIR],
                Gio.SubprocessFlags.STDOUT_PIPE,
            );
            proc.communicate_utf8_async(null, null, (_p, res) => {
                try {
                    const [, stdout] = proc.communicate_utf8_finish(res);
                    if (!stdout) return;
                    const data = JSON.parse(stdout.trim());
                    wifiStatus.set(data.wifi || "Aus");
                    wifiEnabled.set(!!data.wifiEnabled);
                    bluetoothStatus.set(data.bluetooth || "Aus");
                    bluetoothEnabled.set(!!data.bluetoothEnabled);
                    vpnActive.set(!!data.vpnActive);
                    nightlightActive.set(!!data.nightlight);
                    nightlightTemp.set(Number(data.nightlightTemp) || 4500);
                    caffeineActive.set(!!data.caffeine);

                    themeMode.set(data.theme || "dark");
                    matugenScheme.set(data.scheme || "scheme-tonal-spot");
                    monitorScale.set(Number(data.scale) || 1.0);
                    monitorTransform.set(String(data.transform || "Normal"));
                    blurEnabled.set(data.blurEnabled !== false);
                    shadowsEnabled.set(data.shadowsEnabled !== false);
                    animEnabled.set(data.animEnabled !== false);
                    focusRingEnabled.set(!!data.focusRingEnabled);

                    audioOutDesc.set(data.audioOut || "Ausgang");
                    audioInDesc.set(data.audioIn || "Mikrofon");
                    clickclickActive.set(!!data.clickclickActive);
                    clickclickPreset.set(data.clickclickPreset || "balonix_cream");
                    clickclickMice.set(data.clickclickMice !== false);
                    clickclickEvents.set(data.clickclickEvents !== false);
                    tabletMouseMode.set(!!data.tabletMouseMode);

                    invalidateThemeCache();
                    drawingArea?.queue_draw();
                } catch (_) {}
            });
        } catch (_) {}
    }

    const categories: RadialCategory[] = buildRadialCategories({
        wifiStatus: () => wifiStatus.get(),
        wifiEnabled: () => wifiEnabled.get(),
        bluetoothStatus: () => bluetoothStatus.get(),
        bluetoothEnabled: () => bluetoothEnabled.get(),
        vpnActive: () => vpnActive.get(),
        nightlightActive: () => nightlightActive.get(),
        nightlightTemp: () => nightlightTemp.get(),
        caffeineActive: () => caffeineActive.get(),
        dndActive: () => dndActive.get(),
        themeMode: () => themeMode.get(),
        matugenScheme: () => matugenScheme.get(),
        monitorScale: () => monitorScale.get(),
        monitorTransform: () => monitorTransform.get(),
        blurEnabled: () => blurEnabled.get(),
        shadowsEnabled: () => shadowsEnabled.get(),
        animEnabled: () => animEnabled.get(),
        focusRingEnabled: () => focusRingEnabled.get(),
        audioOutDesc: () => audioOutDesc.get(),
        audioInDesc: () => audioInDesc.get(),
        clickclickActive: () => clickclickActive.get(),
        clickclickPreset: () => clickclickPreset.get(),
        clickclickMice: () => clickclickMice.get(),
        clickclickEvents: () => clickclickEvents.get(),
        tabletMouseMode: () => tabletMouseMode.get(),
    });

    function getLevelItems(): RadialSliceItem[] {
        const lvl = currentLevel.get();
        if (lvl === "root") {
            return categories.map(cat => ({
                name: cat.name,
                icon: cat.icon,
                desc: cat.desc,
            }));
        }
        if (lvl === "sub") {
            const cat = categories[selectedCategoryIndex.get()];
            return cat?.items || [];
        }
        if (lvl === "subsub") {
            const cat = categories[selectedCategoryIndex.get()];
            const item = cat?.items?.[selectedSubItemIndex.get()];
            return item?.subItems || [];
        }
        return [];
    }

    function getActiveSlices(): RadialSliceItem[] {
        return paginateSlices(getLevelItems(), pageIndex.get(), (next, pages) => ({
            name: next === 0 ? "Anfang" : `Weiter ${next + 1}/${pages}`,
            icon: next === 0 ? "‹" : "›",
            desc: `Seite ${next + 1} von ${pages}`,
            page: next,
        }));
    }

    function spawnAndRefresh(cmd: string, refreshAfter: boolean) {
        try {
            const proc = Gio.Subprocess.new(["bash", "-c", cmd], Gio.SubprocessFlags.NONE);
            if (refreshAfter) {
                proc.wait_async(null, () => {
                    invalidateThemeCache();
                    querySystemStatus();
                    GLib.timeout_add(GLib.PRIORITY_DEFAULT, 320, () => {
                        if (isOpen.get()) {
                            invalidateThemeCache();
                            querySystemStatus();
                        }
                        return GLib.SOURCE_REMOVE;
                    });
                });
            }
        } catch (_) {}
    }

    function activateIndex(idx: number) {
        const slices = getActiveSlices();
        if (idx < 0 || idx >= slices.length) return;
        const item = slices[idx];

        if (typeof item.page === "number") {
            pageIndex.set(item.page);
            hoveredIndex.set(-1);
            startLevelAnim(1);
            drawingArea?.queue_draw();
            return;
        }

        const lvl = currentLevel.get();
        if (lvl === "root") {
            selectedCategoryIndex.set(idx);
            currentLevel.set("sub");
            pageIndex.set(0);
            hoveredIndex.set(-1);
            startLevelAnim(1);
            drawingArea?.queue_draw();
        } else if (lvl === "sub" && item.subItems && item.subItems.length > 0) {
            selectedSubItemIndex.set(idx);
            currentLevel.set("subsub");
            pageIndex.set(0);
            hoveredIndex.set(-1);
            startLevelAnim(1);
            drawingArea?.queue_draw();
        } else {
            const stayOpen = !!(item.action && LIVE_REFRESH_ACTIONS.has(item.action));
            executeRadialAction(item, stayOpen, {
                wifiEnabled: () => wifiEnabled.get(),
                bluetoothEnabled: () => bluetoothEnabled.get(),
                spawnAndRefresh,
                queueDraw: () => drawingArea?.queue_draw(),
            });
            if (!stayOpen) {
                closeMenu(true);
            }
        }
    }

    function goBack() {
        if (pageIndex.get() > 0) {
            pageIndex.set(pageIndex.get() - 1);
            hoveredIndex.set(-1);
            startLevelAnim(-1);
            drawingArea?.queue_draw();
            return;
        }

        const lvl = currentLevel.get();
        if (lvl === "subsub") {
            currentLevel.set("sub");
            selectedSubItemIndex.set(-1);
            hoveredIndex.set(-1);
            startLevelAnim(-1);
            drawingArea?.queue_draw();
        } else if (lvl === "sub") {
            currentLevel.set("root");
            selectedCategoryIndex.set(-1);
            hoveredIndex.set(-1);
            startLevelAnim(-1);
            drawingArea?.queue_draw();
        } else {
            closeMenu();
        }
    }

    function openMenu() {
        invalidateThemeCache();
        querySystemStatus();
        currentLevel.set("root");
        selectedCategoryIndex.set(-1);
        selectedSubItemIndex.set(-1);
        pageIndex.set(0);
        hoveredIndex.set(-1);
        if (!windowShown.get()) {
            openSpring.value = 0;
            openSpring.velocity = 0;
            openSpring.startValue = 0;
            levelSpring.value = 1;
            levelSpring.velocity = 0;
            levelSpring.target = 1;
            levelSpring.startValue = 1;
            resetHoverSprings();
        }
        windowShown.set(true);
        isOpen.set(true);
        soundService.play("radial_open");
        if (win) {
            win.set_keymode(Astal.Keymode.EXCLUSIVE);
            GLib.idle_add(GLib.PRIORITY_DEFAULT, () => {
                win?.grab_focus();
                return GLib.SOURCE_REMOVE;
            });
        }
        startOpenAnim(true);
        drawingArea?.queue_draw();
    }

    function closeMenu(silent = false) {
        if (!isOpen.get()) return;
        isOpen.set(false);
        if (!silent) {
            soundService.play("radial_close");
        }
        if (win) {
            win.set_keymode(Astal.Keymode.NONE);
        }
        startOpenAnim(false);
    }

    function toggleMenu() {
        if (isOpen.get()) closeMenu();
        else openMenu();
    }

    const connector = gdkmonitor.connector || "";
    radialControllers.set(connector, toggleMenu);

    return <window
        name="radial-menu"
        namespace="astal-radial-menu"
        gdkmonitor={gdkmonitor}
        exclusivity={Astal.Exclusivity.IGNORE}
        layer={Astal.Layer.OVERLAY}
        anchor={TOP | BOTTOM | LEFT | RIGHT}
        keymode={bind(isOpen).as(open => open ? Astal.Keymode.EXCLUSIVE : Astal.Keymode.NONE)}
        visible={bind(windowShown)}
        setup={(self) => {
            win = self;
            const keyCtrl = new Gtk.EventControllerKey();
            keyCtrl.connect("key-pressed", (_ctrl, keyval) => {
                if (!isOpen.get()) return false;

                if (keyval >= Gdk.KEY_1 && keyval <= Gdk.KEY_6) {
                    activateIndex(keyval - Gdk.KEY_1);
                    return true;
                }
                if (keyval >= Gdk.KEY_KP_1 && keyval <= Gdk.KEY_KP_6) {
                    activateIndex(keyval - Gdk.KEY_KP_1);
                    return true;
                }

                if (keyval === Gdk.KEY_0 || keyval === Gdk.KEY_KP_0 || keyval === Gdk.KEY_Escape || keyval === Gdk.KEY_BackSpace) {
                    goBack();
                    return true;
                }

                if (keyval === Gdk.KEY_Return || keyval === Gdk.KEY_KP_Enter || keyval === Gdk.KEY_space) {
                    const idx = hoveredIndex.get();
                    activateIndex(idx >= 0 ? idx : 0);
                    return true;
                }

                if (keyval === Gdk.KEY_Right || keyval === Gdk.KEY_Down) {
                    const slices = getActiveSlices();
                    if (slices.length > 0) {
                        const cur = hoveredIndex.get();
                        const next = cur < 0 ? 0 : (cur + 1) % slices.length;
                        setHoverTarget(next);
                        return true;
                    }
                }

                if (keyval === Gdk.KEY_Left || keyval === Gdk.KEY_Up) {
                    const slices = getActiveSlices();
                    if (slices.length > 0) {
                        const cur = hoveredIndex.get();
                        const prev = cur <= 0 ? slices.length - 1 : cur - 1;
                        setHoverTarget(prev);
                        return true;
                    }
                }

                return false;
            });
            self.add_controller(keyCtrl);

            const scrollCtrl = new Gtk.EventControllerScroll({
                flags: Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.HORIZONTAL,
            });
            scrollCtrl.connect("scroll", (_ctrl, dx, dy) => {
                if (!isOpen.get()) return false;
                const slices = getActiveSlices();
                if (slices.length <= 0) return false;
                const cur = hoveredIndex.get();
                if (dy > 0 || dx > 0) {
                    const next = cur < 0 ? 0 : (cur + 1) % slices.length;
                    setHoverTarget(next);
                    return true;
                } else if (dy < 0 || dx < 0) {
                    const prev = cur <= 0 ? slices.length - 1 : cur - 1;
                    setHoverTarget(prev);
                    return true;
                }
                return false;
            });
            self.add_controller(scrollCtrl);
        }}
    >
        <box
            cssClasses={["radial-scrim"]}
            halign={Gtk.Align.FILL}
            valign={Gtk.Align.FILL}
            hexpand={true}
            vexpand={true}
            setup={(scrimBox) => {
                const scrimClick = new Gtk.GestureClick();
                scrimClick.connect("pressed", (_gesture, _n_press, x, y) => {
                    const cx = scrimBox.get_width() / 2;
                    const cy = scrimBox.get_height() / 2;
                    if (Math.hypot(x - cx, y - cy) <= 346) return;
                    closeMenu();
                });
                scrimBox.add_controller(scrimClick);
            }}
        >
            <centerbox
                halign={Gtk.Align.CENTER}
                valign={Gtk.Align.CENTER}
                hexpand={true}
                vexpand={true}
            >
                <box />
                <box
                    orientation={Gtk.Orientation.VERTICAL}
                    spacing={8}
                    halign={Gtk.Align.CENTER}
                    valign={Gtk.Align.CENTER}
                >
                    {/* Radial Wheel Drawing Area (760x760) */}
                    <box
                        widthRequest={760}
                        heightRequest={760}
                        halign={Gtk.Align.CENTER}
                        valign={Gtk.Align.CENTER}
                        setup={(boxSelf) => {
                            drawingArea = new Gtk.DrawingArea({
                                width_request: 760,
                                height_request: 760,
                            });

                            drawingArea.connect("destroy", () => stopTick());

                            drawingArea.connect("map", () => {
                                if (openSpring.value !== openSpring.target || levelSpring.value !== levelSpring.target) {
                                    ensureTick();
                                }
                            });

                            drawingArea.set_draw_func((_self, cr, w, h) => {
                                drawRadialWheel(cr, w, h, {
                                    slices: getActiveSlices(),
                                    categories,
                                    hoveredIndex: hoveredIndex.get(),
                                    level: currentLevel.get(),
                                    selectedCategoryIndex: selectedCategoryIndex.get(),
                                    selectedSubItemIndex: selectedSubItemIndex.get(),
                                    animT: openSpring.value,
                                    levelAnimT: levelSpring.value,
                                    levelAnimDir,
                                    hoverAnimT: hoverSprings[hoveredIndex.get()]?.value ?? 0,
                                    hoverAmounts: hoverSprings.map((hs) => hs.value),
                                });
                            });

                            const motion = new Gtk.EventControllerMotion();
                            motion.connect("motion", (_ctrl, x, y) => {
                                const cx = (drawingArea.get_width() || 760) / 2;
                                const cy = (drawingArea.get_height() || 760) / 2;
                                const dx = x - cx;
                                const dy = y - cy;
                                const dist = Math.hypot(dx, dy);

                                if (dist < 116 || dist > 328) {
                                    if (hoveredIndex.get() !== -1) {
                                        setHoverTarget(-1);
                                    }
                                } else {
                                    const slices = getActiveSlices();
                                    const idx = petalIndexAt(dx, dy, slices.length);

                                    if (idx >= 0 && idx < slices.length && idx !== hoveredIndex.get()) {
                                        setHoverTarget(idx);
                                    }
                                }
                            });
                            motion.connect("leave", () => {
                                if (hoveredIndex.get() !== -1) {
                                    setHoverTarget(-1);
                                }
                            });
                            drawingArea.add_controller(motion);

                            const click = new Gtk.GestureClick();
                            click.set_button(0);
                            click.connect("pressed", (_gesture, _n_press, x, y) => {
                                const btn = click.get_current_button();
                                if (btn === 3) {
                                    goBack();
                                    return;
                                }
                                const cx = (drawingArea.get_width() || 760) / 2;
                                const cy = (drawingArea.get_height() || 760) / 2;
                                const dx = x - cx;
                                const dy = y - cy;
                                const dist = Math.hypot(dx, dy);

                                if (dist < 116) {
                                    if (currentLevel.get() !== "root") {
                                        goBack();
                                    } else {
                                        closeMenu();
                                    }
                                } else if (dist <= 328) {
                                    const slices = getActiveSlices();
                                    const idx = petalIndexAt(dx, dy, slices.length);
                                    if (idx >= 0 && idx < slices.length) {
                                        activateIndex(idx);
                                    }
                                } else {
                                    closeMenu();
                                }
                            });
                            drawingArea.add_controller(click);

                            boxSelf.append(drawingArea);
                        }}
                    />

                </box>
                <box />
            </centerbox>
        </box>
    </window>;
}
