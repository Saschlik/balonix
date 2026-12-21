import { Gdk } from "astal/gtk4";

export interface MonitorMetrics {
    width: number;
    height: number;
    // Raster-Parameter (Quelle: configs/niri/source/layout.kdl)
    strutSide: number;
    strutTop: number;
    strutBottom: number;
    gap: number;
    pillHeight: number;
    pillTopMargin: number;
    navButtonSize: number;
    maxPillWidth: number;
    navLeftMarginWide: number;
    navRightMarginWide: number;
    // daraus abgeleitete Kanten
    windowLeftMargin: number;
    windowRightMargin: number;
    windowTopMargin: number;
    windowBottomMargin: number;
    navLeftMargin: number;
    navRightMargin: number;
    usableWidth: number;
    niriGap: number;
    oneThirdWidth: number;
    targetExpandedWidth: number;
    targetBannerWidth: number;
    usableHeight: number;
    targetExpandedHeight: number;
    isSmallScreen: boolean;
}

export function getMonitorMetrics(gdkmonitor: Gdk.Monitor): MonitorMetrics {
    const geo = gdkmonitor.get_geometry();
    const width = geo.width || 1920;
    const height = geo.height || 1080;

    // ── Raster-Parameter — einzige Quelle: configs/niri/source/layout.kdl ─────
    //   gap 12 · zwei Kreise a 36, ein Gap dazwischen
    //   strutSide = 2*36 + 2g = 96   (Kreise 12..48 und 60..96, Strut endet am Kreis)
    //   strutTop  = g + 36 = 48      -> Fenster 1704 x 1008, keine Reserve
    const gap = 12;
    const navButtonSize = 36;
    const strutSide = 2 * navButtonSize + 2 * gap;   // 96
    const strutTop = gap + navButtonSize;            // 48
    const strutBottom = 0;               // unten nur die Gap

    const pillHeight = navButtonSize;
    const pillWidth = 2 * navButtonSize; // 72 (Morphing-Grenze, zwei Kreise + Gap = 84)
    const pillTopMargin = gap;
    const maxPillWidth = pillWidth;

    // Abgeleitete Kanten — nie hart kodieren.
    const windowLeftMargin = strutSide + gap;       // 108
    const windowRightMargin = strutSide + gap;      // 108
    const windowTopMargin = strutTop + gap;         // 60
    const windowBottomMargin = strutBottom + gap;   // 12

    // Nav-Kreise: alle Abstaende sind die Gap, auch zum Strut-Ende (G6).
    // einzeln (1 Kreis):   60 … 96   (buendig am Strut-Ende)
    // doppelt (2 Kreise):  12 … 48 und 60 … 96
    const navLeftMargin = Math.max(8, strutSide - navButtonSize);
    const navRightMargin = Math.max(8, strutSide - navButtonSize);
    const navLeftMarginWide = gap;
    const navRightMarginWide = gap;

    // Niri window gap (layout.kdl: gaps 12). Reused as the breathing room
    // between two expanded pills, so they never touch pixel-perfectly.
    const niriGap = gap;

    // 1. Usable canvas width & the 1/3 canvas rule (Breite <= 1/3 Canvas)
    const usableWidth = Math.max(300, width - windowLeftMargin - windowRightMargin);
    const unexpandedCenterWidth = 360;

    // Three 1/3 slots plus the two Niri gaps between them must fit into the
    // usable canvas, and the screen-centered slot must keep the gap to both
    // outer slots. Without this reservation, three 1/3 pills fill the canvas
    // exactly and touch pixel-perfectly as soon as two of them are open.
    const slotBudget = Math.floor((usableWidth - 2 * niriGap) / 3);
    const centeredSlotBudget = Math.floor(
        Math.min(
            width / 2 - windowLeftMargin - niriGap,
            width / 2 - windowRightMargin - niriGap,
        ) * (2 / 3),
    );
    const oneThirdWidth = Math.max(280, Math.min(slotBudget, centeredSlotBudget));

    // Collision & Viewport check:
    // Small screen if:
    // 1. Portrait orientation (height > width, e.g. 1200x1920)
    // 2. Narrow monitor (width < 1400)
    // 3. Collision between 1/3 expanded left pill and center pill
    const leftPillRightEdge = windowLeftMargin + oneThirdWidth;
    const centerPillLeftEdge = (width / 2) - (unexpandedCenterWidth / 2);
    const isPortrait = height > width;
    const isNarrow = width < 1400;
    const isSmallScreen = isPortrait || isNarrow || (leftPillRightEdge >= (centerPillLeftEdge - 20));

    const targetExpandedWidth = isSmallScreen ? usableWidth : oneThirdWidth;

    // 1b. Notification banner width: the 1/3 canvas rule applies here too.
    // Notifications never stretch across the whole viewport — on narrow
    // screens they keep their compact width and grow in height instead. The
    // right edge still keeps the Niri gap to the centered omni pill.
    const freeLeftOfCenter = centerPillLeftEdge - windowLeftMargin - niriGap;
    const targetBannerWidth = Math.max(
        Math.min(260, usableWidth),
        Math.min(oneThirdWidth, freeLeftOfCenter),
    );

    // 2. Usable canvas height & the 2/3 canvas rule (Höhe idealerweise 2/3 Canvas)
    const usableHeight = Math.max(300, height - windowTopMargin - windowBottomMargin);
    const targetExpandedHeight = Math.floor(usableHeight * (2 / 3));

    return {
        width,
        height,
        strutSide,
        strutTop,
        strutBottom,
        gap,
        pillHeight,
        pillTopMargin,
        navButtonSize,
        maxPillWidth,
        navLeftMarginWide,
        navRightMarginWide,
        windowLeftMargin,
        windowRightMargin,
        windowTopMargin,
        windowBottomMargin,
        navLeftMargin,
        navRightMargin,
        usableWidth,
        niriGap,
        oneThirdWidth,
        targetExpandedWidth,
        targetBannerWidth,
        usableHeight,
        targetExpandedHeight,
        isSmallScreen,
    };
}
