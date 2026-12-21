import test from "node:test";
import assert from "node:assert/strict";
import {
    hexToRgb,
    mixRgb,
    rgbLuminance,
    bestContrastColor,
    pageCount,
    paginateSlices,
    sliceIndexAt,
    petalIndexAt,
} from "../../configs/astal/lib/radialMath.ts";

test("hexToRgb handles 6-digit, 3-digit shorthand, and invalid values", () => {
    assert.deepEqual(hexToRgb("#ffffff"), { r: 1, g: 1, b: 1 });
    assert.deepEqual(hexToRgb("#0f0"), { r: 0, g: 1, b: 0 });
    assert.deepEqual(hexToRgb("not-a-color"), { r: 0.5, g: 0.5, b: 0.5 });
});

test("mixRgb clamps weights and interpolates linearly", () => {
    const black = { r: 0, g: 0, b: 0 };
    const white = { r: 1, g: 1, b: 1 };
    assert.deepEqual(mixRgb(black, white, -2), black);
    assert.deepEqual(mixRgb(black, white, 5), white);
    assert.deepEqual(mixRgb(black, white, 0.5), { r: 0.5, g: 0.5, b: 0.5 });
});

test("bestContrastColor selects higher luminance contrast candidate", () => {
    const darkBg = { r: 0.08, g: 0.1, b: 0.12 };
    const darkText = { r: 0.1, g: 0.1, b: 0.1 };
    const lightText = { r: 0.95, g: 0.95, b: 0.95 };
    assert.deepEqual(bestContrastColor(darkBg, darkText, lightText), lightText);
    assert.ok(rgbLuminance(lightText) > rgbLuminance(darkBg));
});

test("pageCount and paginateSlices respect MAX_SLICES and wrap navigation", () => {
    assert.equal(pageCount(6), 1);
    assert.equal(pageCount(7), 2);
    assert.equal(pageCount(11), 3);

    const items = ["a", "b", "c", "d", "e", "f", "g"];
    const p0 = paginateSlices(items, 0, (next) => `nav:${next}`);
    assert.deepEqual(p0, ["a", "b", "c", "d", "e", "nav:1"]);

    const p1 = paginateSlices(items, 1, (next) => `nav:${next}`);
    assert.deepEqual(p1, ["f", "g", "nav:0"]);
});

test("sliceIndexAt starts at top center (12 o'clock) and progresses clockwise", () => {
    assert.equal(sliceIndexAt(1, -200, 4), 0);   // 12 o'clock+ -> quadrant [12, 3) = slice 0
    assert.equal(sliceIndexAt(200, 1, 4), 1);    // 3 o'clock+  -> quadrant [3, 6)  = slice 1
    assert.equal(sliceIndexAt(-1, 200, 4), 2);   // 6 o'clock+  -> quadrant [6, 9)  = slice 2
    assert.equal(sliceIndexAt(-200, -1, 4), 3);  // 9 o'clock+  -> quadrant [9, 12) = slice 3
});

test("petalIndexAt centers petal 0 at 12 o'clock and progresses clockwise", () => {
    // 6 Petals: 12, 2, 4, 6, 8, 10 Uhr
    assert.equal(petalIndexAt(0, -200, 6), 0);
    assert.equal(petalIndexAt(173, -100, 6), 1);
    assert.equal(petalIndexAt(173, 100, 6), 2);
    assert.equal(petalIndexAt(0, 200, 6), 3);
    assert.equal(petalIndexAt(-173, 100, 6), 4);
    assert.equal(petalIndexAt(-173, -100, 6), 5);

    // 3 Petals: 12, 4, 8 Uhr
    assert.equal(petalIndexAt(0, -200, 3), 0);
    assert.equal(petalIndexAt(173, 100, 3), 1);
    assert.equal(petalIndexAt(-173, 100, 3), 2);
});
