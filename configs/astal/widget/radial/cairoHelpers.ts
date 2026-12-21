import cairo from "gi://cairo";

// ── Cairo Pfad- & 3D-Shadow-Helfer (strikt ohne Borders) ─────────────
export function traceRoundedWedge(
    cr: any,
    cx: number,
    cy: number,
    rIn: number,
    rOut: number,
    aStart: number,
    aEnd: number,
    cornerRadius: number,
): void {
    const safeRIn = Math.max(12, rIn);
    const safeROut = Math.max(safeRIn + 12, rOut);
    const safeCorner = Math.min(cornerRadius, (safeROut - safeRIn) * 0.42);

    const dThetaOut = Math.asin(Math.min(0.98, safeCorner / Math.max(1, safeROut - safeCorner)));
    const dThetaIn = Math.asin(Math.min(0.98, safeCorner / Math.max(1, safeRIn + safeCorner)));

    const c1Ang = aStart + dThetaOut;
    const c1X = cx + (safeROut - safeCorner) * Math.cos(c1Ang);
    const c1Y = cy + (safeROut - safeCorner) * Math.sin(c1Ang);

    const c2Ang = aEnd - dThetaOut;
    const c2X = cx + (safeROut - safeCorner) * Math.cos(c2Ang);
    const c2Y = cy + (safeROut - safeCorner) * Math.sin(c2Ang);

    const c3Ang = aEnd - dThetaIn;
    const c3X = cx + (safeRIn + safeCorner) * Math.cos(c3Ang);
    const c3Y = cy + (safeRIn + safeCorner) * Math.sin(c3Ang);

    const c4Ang = aStart + dThetaIn;
    const c4X = cx + (safeRIn + safeCorner) * Math.cos(c4Ang);
    const c4Y = cy + (safeRIn + safeCorner) * Math.sin(c4Ang);

    const lOut = Math.sqrt(Math.max(0, Math.pow(safeROut - safeCorner, 2) - Math.pow(safeCorner, 2)));
    const lIn = Math.sqrt(Math.max(0, Math.pow(safeRIn + safeCorner, 2) - Math.pow(safeCorner, 2)));

    cr.moveTo(cx + safeROut * Math.cos(c1Ang), cy + safeROut * Math.sin(c1Ang));
    cr.arc(cx, cy, safeROut, c1Ang, c2Ang);
    cr.arc(c2X, c2Y, safeCorner, c2Ang, aEnd + Math.PI / 2);
    cr.lineTo(cx + lIn * Math.cos(aEnd), cy + lIn * Math.sin(aEnd));
    cr.arc(c3X, c3Y, safeCorner, aEnd + Math.PI / 2, c3Ang + Math.PI);
    cr.arcNegative(cx, cy, safeRIn, c3Ang, c4Ang);
    cr.arc(c4X, c4Y, safeCorner, c4Ang + Math.PI, aStart - Math.PI / 2);
    cr.lineTo(cx + lOut * Math.cos(aStart), cy + lOut * Math.sin(aStart));
    cr.arc(c1X, c1Y, safeCorner, aStart - Math.PI / 2, c1Ang);
    cr.closePath();
}

function quadToCubic(
    cr: any,
    x0: number,
    y0: number,
    qx: number,
    qy: number,
    x2: number,
    y2: number,
): void {
    cr.curveTo(
        x0 + (2 / 3) * (qx - x0),
        y0 + (2 / 3) * (qy - y0),
        x2 + (2 / 3) * (qx - x2),
        y2 + (2 / 3) * (qy - y2),
        x2,
        y2,
    );
}

const V2_R_OUT = 405.422;
const V2_R_HEX = 163.082 / V2_R_OUT;
const V2_XC = 71.39375 / V2_R_OUT;
const V2_YC = -315.5957 / V2_R_OUT;
const V2_R = 89.8263 / V2_R_OUT;
const V2_TAN30 = Math.tan(Math.PI / 6);
const V2_COS30 = Math.cos(Math.PI / 6);

/**
 * Zeichnet ein einzelnes, massives BalonixOS-Blütenblatt (ohne Innenlöcher),
 * ausgerichtet entlang `midAngle` (Blatt 0 auf 12 Uhr = -π/2).
 *
 * Für `count === 6` nutzt es exakt die reine Kreisbogen-Außenkontur des
 * offiziellen BalonixOS-Logos v2 (`docs/brand/BALONIX_LOGO_SPECIFICATION.md`);
 * für `count = 2..5` erzeugt es eine parametrische Doppelbogen-Blütenform.
 */
export function traceBalonixPetal(
    cr: any,
    cx: number,
    cy: number,
    midAngle: number,
    rIn: number,
    rOut: number,
    count: number,
    expand = 0,
): void {
    cr.save();
    cr.translate(cx, cy);
    cr.rotate(midAngle + Math.PI / 2);

    if (count === 6) {
        const S = Math.max(40, rOut + expand);
        const xc = V2_XC * S;
        const yc = V2_YC * S;
        const R = V2_R * S;

        // Tangentenpunkt der äußeren 30°-Flanke an den rechten Bauchkreis
        const xF = xc + R * V2_COS30;
        const yF = yc + R * 0.5;
        const yB = -V2_R_HEX * rOut + expand * 0.5;
        const xB = xF - (yB - yF) * V2_TAN30;

        const dx = xF - xB;
        const dy = yF - yB;
        const len = Math.max(1, Math.hypot(dx, dy));
        const ux = dx / len;
        const uy = dy / len;
        const t = Math.min(16, S * 0.052, len * 0.25);

        const cleftDy = -Math.sqrt(Math.max(0, R * R - xc * xc));
        const angFlankR = Math.PI / 6;
        const angCleftR = Math.atan2(cleftDy, -xc);
        const angCleftL = Math.atan2(cleftDy, xc);
        const angFlankL = -(7 * Math.PI) / 6;

        cr.moveTo(-xB + t, yB);
        cr.lineTo(xB - t, yB);
        quadToCubic(cr, xB - t, yB, xB, yB, xB + t * ux, yB + t * uy);
        cr.lineTo(xF, yF);

        // Exakte reine Kreisbögen des offiziellen v2-Logos (rechts -> Kerbe -> links)
        cr.arcNegative(xc, yc, R, angFlankR, angCleftR);
        cr.arcNegative(-xc, yc, R, angCleftL, angFlankL);

        cr.lineTo(-xB - t * ux, yB + t * uy);
        quadToCubic(cr, -xB - t * ux, yB + t * uy, -xB, yB, -xB + t, yB);
        cr.closePath();
    } else if (count >= 2) {
        const sliceAngle = (2 * Math.PI) / count;
        const halfAng = sliceAngle / 2;
        const halfGap = Math.max(0.5, 4.2 - expand * 0.45);
        const safeRIn = Math.max(16, rIn - expand * 0.4);
        const safeROut = Math.max(safeRIn + 24, rOut + expand);

        const aIn = Math.max(0.06, halfAng - Math.asin(Math.min(0.85, halfGap / safeRIn)));
        const rSh = safeROut * 0.80;
        const aSh = Math.max(0.06, halfAng - Math.asin(Math.min(0.85, halfGap / rSh)));

        const rxIn = safeRIn * Math.sin(aIn);
        const ryIn = -safeRIn * Math.cos(aIn);
        const rxSh = rSh * Math.sin(aSh);
        const rySh = -rSh * Math.cos(aSh);

        const dx = rxSh - rxIn;
        const dy = rySh - ryIn;
        const flankLen = Math.max(1, Math.hypot(dx, dy));
        const ux = dx / flankLen;
        const uy = dy / flankLen;

        const dAng = Math.min(aIn * 0.35, 16 / safeRIn);
        const t = Math.min(16, flankLen * 0.20);

        const arcStartAng = -Math.PI / 2 - (aIn - dAng);
        const arcEndAng = -Math.PI / 2 + (aIn - dAng);
        const lxArc = safeRIn * Math.cos(arcStartAng);
        const lyArc = safeRIn * Math.sin(arcStartAng);
        const rxArc = safeRIn * Math.cos(arcEndAng);
        const ryArc = safeRIn * Math.sin(arcEndAng);

        cr.moveTo(lxArc, lyArc);
        cr.arc(0, 0, safeRIn, arcStartAng, arcEndAng);
        quadToCubic(cr, rxArc, ryArc, rxIn, ryIn, rxIn + t * ux, ryIn + t * uy);
        cr.lineTo(rxSh, rySh);

        const aCrest = Math.min(halfAng * 0.44, 0.38);
        const cxCrest = safeROut * Math.sin(aCrest);
        const cyCrest = -safeROut * Math.cos(aCrest);
        const rDimple = Math.abs(cyCrest) * (count >= 4 ? 0.90 : 0.92);

        const spanSh = Math.hypot(cxCrest - rxSh, cyCrest - rySh);
        const shHandle = spanSh * 0.38;
        const lobeHandle = cxCrest * 0.44;
        const cleftW = Math.min(cxCrest * 0.34, safeROut * 0.045);
        const cleftH = Math.max(8, Math.abs(cyCrest) - rDimple);

        // Rechte Bogenkrone -> Scheitel -> zentrale Kerbe -> linke Bogenkrone
        cr.curveTo(
            rxSh + ux * shHandle * 0.55,
            rySh + uy * shHandle * 0.55,
            cxCrest + Math.cos(aCrest) * shHandle,
            cyCrest + Math.sin(aCrest) * shHandle,
            cxCrest,
            cyCrest,
        );
        cr.curveTo(
            cxCrest - Math.cos(aCrest) * lobeHandle,
            cyCrest - Math.sin(aCrest) * lobeHandle,
            cleftW,
            -rDimple - cleftH * 0.55,
            0,
            -rDimple,
        );
        cr.curveTo(
            -cleftW,
            -rDimple - cleftH * 0.55,
            -cxCrest + Math.cos(aCrest) * lobeHandle,
            cyCrest - Math.sin(aCrest) * lobeHandle,
            -cxCrest,
            cyCrest,
        );
        cr.curveTo(
            -cxCrest - Math.cos(aCrest) * shHandle,
            cyCrest + Math.sin(aCrest) * shHandle,
            -rxSh - ux * shHandle * 0.55,
            rySh + uy * shHandle * 0.55,
            -rxSh,
            rySh,
        );

        cr.lineTo(-rxIn - t * ux, ryIn + t * uy);
        quadToCubic(cr, -rxIn - t * ux, ryIn + t * uy, -rxIn, ryIn, lxArc, lyArc);
        cr.closePath();
    } else {
        cr.arc(0, 0, Math.max(24, rOut + expand), 0, 2 * Math.PI);
        cr.closePath();
    }

    cr.restore();
}

export function traceRoundedHexagon(
    cr: any,
    cx: number,
    cy: number,
    apothem: number,
    cornerRadius: number,
    rotation = 0,
): void {
    const circumR = apothem / Math.cos(Math.PI / 6);
    const pts: Array<[number, number]> = [];
    for (let k = 0; k < 6; k++) {
        const ang = rotation + k * (Math.PI / 3);
        pts.push([cx + circumR * Math.cos(ang), cy + circumR * Math.sin(ang)]);
    }
    const trim = Math.min(cornerRadius, circumR * 0.42);
    for (let k = 0; k < 6; k++) {
        const prev = pts[(k + 5) % 6];
        const cur = pts[k];
        const next = pts[(k + 1) % 6];

        const v1x = prev[0] - cur[0];
        const v1y = prev[1] - cur[1];
        const l1 = Math.max(1, Math.hypot(v1x, v1y));
        const pInX = cur[0] + (v1x / l1) * trim;
        const pInY = cur[1] + (v1y / l1) * trim;

        const v2x = next[0] - cur[0];
        const v2y = next[1] - cur[1];
        const l2 = Math.max(1, Math.hypot(v2x, v2y));
        const pOutX = cur[0] + (v2x / l2) * trim;
        const pOutY = cur[1] + (v2y / l2) * trim;

        if (k === 0) cr.moveTo(pInX, pInY);
        else cr.lineTo(pInX, pInY);
        quadToCubic(cr, pInX, pInY, cur[0], cur[1], pOutX, pOutY);
    }
    cr.closePath();
}

export function traceCapsule(cr: any, x: number, y: number, w: number, h: number): void {
    const r = h / 2;
    cr.moveTo(x + r, y + h);
    cr.arc(x + r, y + r, r, Math.PI / 2, (3 * Math.PI) / 2);
    cr.arc(x + w - r, y + r, r, -Math.PI / 2, Math.PI / 2);
    cr.closePath();
}

export function traceCircle(cr: any, cx: number, cy: number, r: number): void {
    cr.moveTo(cx + r, cy);
    cr.arc(cx, cy, r, 0, 2 * Math.PI);
    cr.closePath();
}

/**
 * Zeichnet einen weichen, mehrstufigen 3D-Schatten ausschließlich außerhalb
 * der Form (via EVEN_ODD Clip), sodass das Innere aktiver Elemente sauber
 * bleibt. Inaktive Elemente rufen diese Funktion niemals auf.
 */
export function drawClippedShadow(
    cr: any,
    w: number,
    h: number,
    clipTrace: () => void,
    shadowTrace: (expand: number, dy: number) => void,
    elevation: number,
    alphaScale: number,
    isDark: boolean,
): void {
    if (alphaScale <= 0.01 || elevation <= 0) return;
    const steps = elevation > 1.2 ? 8 : 6;
    const maxSpread = 7 + elevation * 5.5;
    const offsetY = 2.0 + elevation * 2.6;
    const peakAlpha = (isDark ? 0.46 : 0.28) * Math.min(1.3, 0.72 + elevation * 0.28) * alphaScale;
    const perLayerBase = peakAlpha / steps;

    cr.save();
    cr.setFillRule(cairo.FillRule.EVEN_ODD);
    cr.newPath();
    cr.rectangle(-64, -64, w + 128, h + 128);
    clipTrace();
    cr.clip();

    cr.setFillRule(cairo.FillRule.WINDING);
    for (let i = 0; i < steps; i++) {
        const frac = (i + 1) / steps;
        const expand = frac * maxSpread;
        const dy = offsetY * (0.28 + 0.72 * frac);
        const layerAlpha = perLayerBase * (1.55 - 0.85 * frac);
        cr.newPath();
        shadowTrace(expand, dy);
        cr.setSourceRGBA(0, 0, 0, Math.max(0.008, layerAlpha));
        cr.fill();
    }
    cr.restore();
}
