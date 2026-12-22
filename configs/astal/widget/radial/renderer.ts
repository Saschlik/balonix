import Pango from "gi://Pango";
import PangoCairo from "gi://PangoCairo";
import { bestContrastColor, clamp01, mixRgb } from "../../lib/radialMath";
import type { RGB } from "../../lib/radialMath";
import {
    drawClippedShadow,
    traceBalonixPetal,
    traceCapsule,
    traceCircle,
    traceRoundedHexagon,
} from "./cairoHelpers";
import { getMatugenTheme } from "./theme";
import type { RadialCategory, RadialSliceItem } from "./types";

export interface RadialDrawState {
    slices: RadialSliceItem[];
    categories: RadialCategory[];
    hoveredIndex: number;
    level: "root" | "sub" | "subsub";
    selectedCategoryIndex: number;
    selectedSubItemIndex: number;
    animT: number;
    levelAnimT: number;
    levelAnimDir: number;
    hoverAnimT: number;
    hoverAmounts?: number[];
}

export function drawRadialWheel(cr: any, w: number, h: number, state: RadialDrawState): void {
    const cx = w / 2;
    const cy = h / 2;
    const { slices, categories, hoveredIndex: hIdx, level: lvl } = state;
    const count = Math.max(1, slices.length);
    const sliceAngle = (2 * Math.PI) / count;
    const gap = 0.046;

    const outerRadius = 310;
    const innerRadius = 124;
    const hubApothem = 113;
    const hubRadius = 115;

    const theme = getMatugenTheme();
    const isRoot = lvl === "root";

    // ── Animations-Transformation (direkt vom VSync-Spring) ──
    const openP = clamp01(state.animT);
    const openSpatial = state.animT;
    const lvlP = clamp01(state.levelAnimT);
    const hoverSpatial = state.hoverAnimT;
    const hoverEffect = clamp01(state.hoverAnimT);
    const rotOffset = (1 - state.levelAnimT) * state.levelAnimDir * 0.14;
    const sliceAlpha = 0.35 + 0.65 * lvlP;

    cr.pushGroup();
    const openScale = 0.90 + 0.10 * openSpatial;
    cr.translate(cx, cy);
    cr.scale(openScale, openScale);
    cr.translate(-cx, -cy);

    const drawSector = (i: number, isAct: boolean) => {
        const midAngle = (i * sliceAngle) - (Math.PI / 2) + rotOffset;
        const hSpatial = state.hoverAmounts
            ? (state.hoverAmounts[i] ?? 0)
            : (i === hIdx ? hoverSpatial : 0);
        const hEffect = clamp01(hSpatial);
        const radialShift = isAct ? Math.max(3, 9 * hSpatial) : 9 * hSpatial;
        const pcx = cx + Math.cos(midAngle) * radialShift;
        const pcy = cy + Math.sin(midAngle) * radialShift;

        // Shadow nur für aktive oder animierte Hover-Elemente (sanfte 3D-Elevation)
        if (isAct || hEffect > 0.01) {
            const elevation = isAct
                ? (1.0 + 0.50 * hEffect)
                : (0.45 + 1.05 * hEffect);
            const shadowAlpha = isAct ? sliceAlpha : sliceAlpha * hEffect;
            drawClippedShadow(
                cr,
                w,
                h,
                () => traceBalonixPetal(cr, pcx, pcy, midAngle, innerRadius, outerRadius, count, 0),
                (expand, dy) => traceBalonixPetal(cr, pcx, pcy + dy, midAngle, innerRadius, outerRadius, count, expand),
                elevation,
                shadowAlpha,
                theme.isDark,
            );
        }

        cr.newPath();
        traceBalonixPetal(cr, pcx, pcy, midAngle, innerRadius, outerRadius, count, 0);

        const idleBase = theme.isDark ? theme.surfaceHighest : theme.surfaceContainer;
        const accentTone = (i % 2 === 0) ? theme.primaryContainer : theme.tertiaryContainer;
        const tintWeight = theme.isDark ? 0.24 : 0.20;
        const baseFill = isAct
            ? mixRgb(theme.primaryContainer, theme.primary, theme.isDark ? 0.30 : 0.22)
            : mixRgb(idleBase, accentTone, tintWeight);
        const baseAlpha = isAct
            ? (theme.isDark ? 0.95 : 0.97)
            : (theme.isDark ? 0.90 : 0.94);

        const fillRgb: RGB = mixRgb(baseFill, theme.primary, hEffect);
        const fillAlpha = (baseAlpha + (1.0 - baseAlpha) * hEffect) * sliceAlpha;

        cr.setSourceRGBA(fillRgb.r, fillRgb.g, fillRgb.b, fillAlpha);
        cr.fill();

        // Optischer Schwerpunkt des Blütenblatts (harmoniert mit der höheren v2-Kerbe)
        const midRadius = count === 6 ? outerRadius * 0.69 : (innerRadius + outerRadius) * 0.445;
        const sx = pcx + Math.cos(midAngle) * midRadius;
        const sy = pcy + Math.sin(midAngle) * midRadius;

        // Farben mit sicherem Kontrast in Light & Dark Mode (smooth Hover-Überblendung)
        const activeFg = bestContrastColor(baseFill, theme.onSurface, theme.onPrimaryContainer);
        const baseIconFg = isAct ? activeFg : theme.primary;
        const baseLabelFg = isAct ? activeFg : theme.onSurface;
        const baseNumFg = isAct ? activeFg : theme.onSurfaceVariant;
        const iconFg = mixRgb(baseIconFg, theme.onPrimary, hEffect);
        const labelFg = mixRgb(baseLabelFg, theme.onPrimary, hEffect);
        const numFg = mixRgb(baseNumFg, theme.onPrimary, hEffect);
        const numAlpha = ((isAct ? 0.62 : 0.50) + (isAct ? 0 : 0.12 * hEffect)) * sliceAlpha;

        // 1. Ruhige, typografische Ziffer am inneren Blattfuß (ohne Kreis-Hintergrund)
        const rNum = innerRadius + 12;
        const nx = pcx + Math.cos(midAngle) * rNum;
        const ny = pcy + Math.sin(midAngle) * rNum;
        const bLayout = PangoCairo.create_layout(cr);
        bLayout.set_font_description(Pango.FontDescription.from_string("Geist Bold 9.5"));
        bLayout.set_text(String(i + 1), -1);
        bLayout.set_width(-1);
        const [bInk] = bLayout.get_pixel_extents();
        cr.setSourceRGBA(numFg.r, numFg.g, numFg.b, numAlpha);
        cr.moveTo(nx - bInk.x - bInk.width / 2, ny - bInk.y - bInk.height / 2);
        PangoCairo.show_layout(cr, bLayout);

        // 2. Freistehendes Icon & zentriertes Label gemeinsam vertikal einmitten
        const iconLayout = PangoCairo.create_layout(cr);
        iconLayout.set_font_description(Pango.FontDescription.from_string("GeistMono Nerd Font Bold 24"));
        iconLayout.set_text(slices[i].icon || "󰋑", -1);
        iconLayout.set_width(-1);
        const [iconInk] = iconLayout.get_pixel_extents();

        const textLayout = PangoCairo.create_layout(cr);
        textLayout.set_font_description(Pango.FontDescription.from_string("Geist Bold 10.5"));
        textLayout.set_text(slices[i].name || "", -1);
        const textBoxW = count === 6 ? 114 : 122;
        textLayout.set_width(textBoxW * Pango.SCALE);
        textLayout.set_alignment(Pango.Alignment.CENTER);
        textLayout.set_wrap(Pango.WrapMode.WORD_CHAR);
        textLayout.set_ellipsize(Pango.EllipsizeMode.END);
        textLayout.set_height(-2);
        const [, textLog] = textLayout.get_pixel_extents();

        const iconH = Math.max(iconInk.height, 22);
        const labelGap = 9;
        const totalH = iconH + labelGap + textLog.height;
        const blockTop = sy - totalH / 2;

        // Icon zentriert in der oberen Blockhälfte
        const iconCenterY = blockTop + iconH / 2;
        cr.setSourceRGBA(iconFg.r, iconFg.g, iconFg.b, sliceAlpha);
        cr.moveTo(sx - iconInk.x - iconInk.width / 2, iconCenterY - iconInk.y - iconInk.height / 2);
        PangoCairo.show_layout(cr, iconLayout);

        // Label sauber unterhalb des Icons
        const textTopY = blockTop + iconH + labelGap;
        cr.setSourceRGBA(labelFg.r, labelFg.g, labelFg.b, sliceAlpha);
        cr.moveTo(sx - textBoxW / 2, textTopY - textLog.y);
        PangoCairo.show_layout(cr, textLayout);

        // Symmetrischer Aktiv-Punkt unterhalb des Labels
        if (isAct) {
            const dotColor = mixRgb(theme.primary, theme.onPrimary, hEffect);
            cr.newPath();
            cr.arc(sx, textTopY + textLog.height + 8, 3.2, 0, 2 * Math.PI);
            cr.setSourceRGBA(dotColor.r, dotColor.g, dotColor.b, 0.95 * sliceAlpha);
            cr.fill();
        }
    };

    // ── Z-Elevation Rendering (sanftes Abklingen ohne Z-Pop) ─────────
    const activeFlags = slices.map(item =>
        typeof item.isActive === "function" ? !!item.isActive() : false
    );
    const getHoverAmount = (i: number) => state.hoverAmounts
        ? clamp01(state.hoverAmounts[i] ?? 0)
        : (i === hIdx ? hoverEffect : 0);

    const drawOrder = slices.map((_, i) => i).sort((a, b) => {
        const scoreA = (a === hIdx ? 10 : 0) + (activeFlags[a] ? 2 : 0) + getHoverAmount(a) * 5;
        const scoreB = (b === hIdx ? 10 : 0) + (activeFlags[b] ? 2 : 0) + getHoverAmount(b) * 5;
        return scoreA - scoreB;
    });
    for (const i of drawOrder) {
        drawSector(i, activeFlags[i]);
    }

    // ── 2. Center Hub ────────────────────────
    cr.newPath();
    if (count === 6) {
        traceRoundedHexagon(cr, cx, cy, hubApothem, 16, rotOffset);
    } else {
        traceCircle(cr, cx, cy, hubRadius);
    }
    const hubBg = theme.isDark ? theme.surfaceHighest : theme.surface;
    cr.setSourceRGBA(hubBg.r, hubBg.g, hubBg.b, 0.98);
    cr.fill();

    const hubLayout = PangoCairo.create_layout(cr);

    if (hIdx >= 0 && hIdx < count) {
        const item = slices[hIdx];

        // Freistehendes Hub-Icon (ohne Kreis-Hintergrund)
        hubLayout.set_text(item.icon || "󰋑", -1);
        hubLayout.set_font_description(Pango.FontDescription.from_string("GeistMono Nerd Font Bold 28"));
        hubLayout.set_width(-1);
        const [hIconInk] = hubLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.primary.r, theme.primary.g, theme.primary.b, 1.0);
        cr.moveTo(cx - hIconInk.x - hIconInk.width / 2, cy - 50 - hIconInk.y - hIconInk.height / 2);
        PangoCairo.show_layout(cr, hubLayout);

        // Hub Title
        const titleBoxW = 186;
        hubLayout.set_text(item.name, -1);
        hubLayout.set_font_description(Pango.FontDescription.from_string("Geist Bold 14"));
        hubLayout.set_width(titleBoxW * Pango.SCALE);
        hubLayout.set_alignment(Pango.Alignment.CENTER);
        hubLayout.set_ellipsize(Pango.EllipsizeMode.END);
        hubLayout.set_height(-1);
        const [, titleLog] = hubLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.primary.r, theme.primary.g, theme.primary.b, 1.0);
        cr.moveTo(cx - titleBoxW / 2, cy - 10 - titleLog.height / 2);
        PangoCairo.show_layout(cr, hubLayout);

        // Status / Beschreibung
        let sub = item.desc || "";
        if (typeof item.getStatus === "function") {
            sub = item.getStatus();
        }
        const descBoxW = 180;
        const descLayout = PangoCairo.create_layout(cr);
        descLayout.set_text(sub, -1);
        descLayout.set_font_description(Pango.FontDescription.from_string("Geist 10.5"));
        descLayout.set_width(descBoxW * Pango.SCALE);
        descLayout.set_alignment(Pango.Alignment.CENTER);
        descLayout.set_wrap(Pango.WrapMode.WORD_CHAR);
        descLayout.set_ellipsize(Pango.EllipsizeMode.END);
        descLayout.set_height(-2);
        const [, descLog] = descLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.onSurfaceVariant.r, theme.onSurfaceVariant.g, theme.onSurfaceVariant.b, 1.0);
        cr.moveTo(cx - descBoxW / 2, cy + 22 - descLog.height / 2);
        PangoCairo.show_layout(cr, descLayout);

        // Ruhige, hintergrundlose Action-Hinweiszeile
        const ctaVerb = typeof item.page === "number"
            ? "Weiter"
            : (item.subItems?.length || isRoot) ? "Öffnen" : "Ausführen";
        const ctaLayout = PangoCairo.create_layout(cr);
        ctaLayout.set_text(`${hIdx + 1} · ${ctaVerb}`, -1);
        ctaLayout.set_font_description(Pango.FontDescription.from_string("Geist Bold 10"));
        ctaLayout.set_width(150 * Pango.SCALE);
        ctaLayout.set_alignment(Pango.Alignment.CENTER);
        const [, ctaLog] = ctaLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.primary.r, theme.primary.g, theme.primary.b, 0.88);
        cr.moveTo(cx - 75, cy + 66 - ctaLog.height / 2);
        PangoCairo.show_layout(cr, ctaLayout);
    } else {
        // Idle Center Hub: ruhig, offen und völlig ohne Hintergrund-Pills
        const isRootLvl = lvl === "root";
        const activeCat = categories[state.selectedCategoryIndex];
        const activeSub = activeCat?.items?.[state.selectedSubItemIndex];

        hubLayout.set_text(isRootLvl ? "󱐌" : "󰌑", -1);
        hubLayout.set_font_description(Pango.FontDescription.from_string("GeistMono Nerd Font Bold 30"));
        hubLayout.set_width(-1);
        const [logoInk] = hubLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.primary.r, theme.primary.g, theme.primary.b, 1.0);
        cr.moveTo(cx - logoInk.x - logoInk.width / 2, cy - 34 - logoInk.y - logoInk.height / 2);
        PangoCairo.show_layout(cr, hubLayout);

        const titleBoxW = 188;
        const titleText = isRootLvl
            ? "BalonixOS"
            : (lvl === "subsub" ? (activeSub?.name || "Optionen") : (activeCat?.name || "Menü"));
        hubLayout.set_text(titleText, -1);
        hubLayout.set_font_description(Pango.FontDescription.from_string("Geist Bold 15"));
        hubLayout.set_width(titleBoxW * Pango.SCALE);
        hubLayout.set_alignment(Pango.Alignment.CENTER);
        hubLayout.set_ellipsize(Pango.EllipsizeMode.END);
        const [, txtLog] = hubLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.onSurface.r, theme.onSurface.g, theme.onSurface.b, 1.0);
        cr.moveTo(cx - titleBoxW / 2, cy + 10 - txtLog.height / 2);
        PangoCairo.show_layout(cr, hubLayout);

        const closeLayout = PangoCairo.create_layout(cr);
        closeLayout.set_text(isRootLvl ? "✕ Schließen" : "󰌑 Zurück", -1);
        closeLayout.set_font_description(Pango.FontDescription.from_string("Geist Medium 10.5"));
        closeLayout.set_width(150 * Pango.SCALE);
        closeLayout.set_alignment(Pango.Alignment.CENTER);
        const [, closeLog] = closeLayout.get_pixel_extents();
        cr.setSourceRGBA(theme.onSurfaceVariant.r, theme.onSurfaceVariant.g, theme.onSurfaceVariant.b, 0.78);
        cr.moveTo(cx - 75, cy + 58 - closeLog.height / 2);
        PangoCairo.show_layout(cr, closeLayout);
    }

    // ── 3. Aktive Breadcrumb-Kapsel (mit weichem Shadow) ──
    if (!isRoot) {
        const cat = categories[state.selectedCategoryIndex];
        const subItem = lvl === "subsub" ? cat?.items?.[state.selectedSubItemIndex] : undefined;
        const bcIcon = subItem?.icon || cat?.icon || "󱐌";
        const bcText = subItem ? `${cat?.name || ""} › ${subItem.name}` : (cat?.name || "");

        const iconL = PangoCairo.create_layout(cr);
        iconL.set_font_description(Pango.FontDescription.from_string("GeistMono Nerd Font Bold 13"));
        iconL.set_text(bcIcon, -1);
        iconL.set_width(-1);
        const [iconInk, iconLog] = iconL.get_pixel_extents();

        const textL = PangoCairo.create_layout(cr);
        textL.set_font_description(Pango.FontDescription.from_string("Geist Bold 11"));
        textL.set_text(bcText, -1);
        textL.set_width(-1);
        const [, textLog] = textL.get_pixel_extents();

        const padX = 14;
        const gapX = 8;
        const bcW = padX * 2 + iconLog.width + gapX + textLog.width;
        const bcH = 28;
        const bcX = cx - bcW / 2;
        const bcY = 8 - (1 - lvlP) * 8;

        drawClippedShadow(
            cr,
            w,
            h,
            () => traceCapsule(cr, bcX, bcY, bcW, bcH),
            (expand, dy) => traceCapsule(cr, bcX - expand * 0.6, bcY + dy - expand * 0.4, bcW + expand * 1.2, bcH + expand * 0.8),
            0.85,
            lvlP,
            theme.isDark,
        );

        cr.newPath();
        traceCapsule(cr, bcX, bcY, bcW, bcH);
        const bcBg = theme.isDark ? theme.surfaceHighest : theme.surface;
        cr.setSourceRGBA(bcBg.r, bcBg.g, bcBg.b, 0.96 * lvlP);
        cr.fill();

        cr.setSourceRGBA(theme.primary.r, theme.primary.g, theme.primary.b, lvlP);
        cr.moveTo(bcX + padX - iconInk.x, bcY + (bcH - iconLog.height) / 2);
        PangoCairo.show_layout(cr, iconL);

        cr.setSourceRGBA(theme.onSurface.r, theme.onSurface.g, theme.onSurface.b, lvlP);
        cr.moveTo(bcX + padX + iconLog.width + gapX, bcY + (bcH - textLog.height) / 2);
        PangoCairo.show_layout(cr, textL);
    }

    cr.popGroupToSource();
    cr.paintWithAlpha(openP);
}
