#!/usr/bin/env python3
"""Broadband physical-impact synthesizer for mechanical keyboard & mouse presets.

Generates 4 non-tonal mechanical switch sound packs (`balonix_cream`,
`balonix_thock`, `balonix_tactile`, `balonix_clicky`) and `mouse.wav` at
48 kHz, 16-bit signed stereo PCM using only Python's standard library.

Uses zero tonal sine oscillators — all timbre comes from multi-bounce
stochastic impact impulses shaped through low-Q biquad acoustic filters and
gentle soft saturation. Licensed under MPL-2.0 / CC0 for BalonixOS.
"""

from dataclasses import dataclass
import json
import math
import os
import random
import shutil
import struct
import wave

SAMPLE_RATE = 48000
MAX_INT16 = 32767

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
REPO_ROOT = os.path.dirname(os.path.dirname(SCRIPT_DIR))
SCRIPTS_PRESETS_DIR = os.path.join(SCRIPT_DIR, "presets")
CONFIGS_CLICKCLICK_DIR = os.path.join(REPO_ROOT, "configs", "clickclick")
CONFIGS_PRESETS_DIR = os.path.join(CONFIGS_CLICKCLICK_DIR, "presets")


@dataclass(frozen=True)
class SwitchProfile:
    name: str
    dur_s: float
    thump_hz: float
    thump_q: float
    thump_amp: float
    body_hz: float
    body_q: float
    body_amp: float
    snap_hz: float
    snap_q: float
    snap_amp: float
    lpf_hz: float
    bounce_ms: float
    settle_ms: float
    pre_amp: float
    bounce_amp: float
    settle_amp: float
    decay_ms: float
    drive: float
    target_peak: float


PROFILES: dict[str, SwitchProfile] = {
    # Warm, creamy, muted broadband POM/PBT thock
    "balonix_cream": SwitchProfile(
        name="balonix_cream",
        dur_s=0.032,
        thump_hz=210.0,
        thump_q=0.78,
        thump_amp=1.30,
        body_hz=780.0,
        body_q=1.05,
        body_amp=0.85,
        snap_hz=2350.0,
        snap_q=1.15,
        snap_amp=0.38,
        lpf_hz=3200.0,
        bounce_ms=1.6,
        settle_ms=3.8,
        pre_amp=0.18,
        bounce_amp=1.00,
        settle_amp=0.28,
        decay_ms=4.8,
        drive=1.65,
        target_peak=0.72,
    ),
    # Deeper, darker, heavy lubed linear thock
    "balonix_thock": SwitchProfile(
        name="balonix_thock",
        dur_s=0.035,
        thump_hz=175.0,
        thump_q=0.75,
        thump_amp=1.45,
        body_hz=640.0,
        body_q=0.95,
        body_amp=0.75,
        snap_hz=1900.0,
        snap_q=1.05,
        snap_amp=0.22,
        lpf_hz=2200.0,
        bounce_ms=1.8,
        settle_ms=4.4,
        pre_amp=0.12,
        bounce_amp=1.00,
        settle_amp=0.24,
        decay_ms=5.5,
        drive=1.75,
        target_peak=0.70,
    ),
    # Crisp two-stage tactile bump + solid bottom-out
    "balonix_tactile": SwitchProfile(
        name="balonix_tactile",
        dur_s=0.030,
        thump_hz=235.0,
        thump_q=0.80,
        thump_amp=1.10,
        body_hz=920.0,
        body_q=1.10,
        body_amp=0.82,
        snap_hz=2950.0,
        snap_q=1.25,
        snap_amp=0.72,
        lpf_hz=5200.0,
        bounce_ms=2.4,
        settle_ms=4.8,
        pre_amp=0.58,
        bounce_amp=1.00,
        settle_amp=0.30,
        decay_ms=4.2,
        drive=1.55,
        target_peak=0.72,
    ),
    # Snappy, bright mechanical click-jacket transient
    "balonix_clicky": SwitchProfile(
        name="balonix_clicky",
        dur_s=0.028,
        thump_hz=255.0,
        thump_q=0.78,
        thump_amp=0.85,
        body_hz=1040.0,
        body_q=1.15,
        body_amp=0.75,
        snap_hz=3750.0,
        snap_q=1.35,
        snap_amp=1.15,
        lpf_hz=7500.0,
        bounce_ms=1.3,
        settle_ms=3.4,
        pre_amp=0.68,
        bounce_amp=1.00,
        settle_amp=0.34,
        decay_ms=3.6,
        drive=1.45,
        target_peak=0.74,
    ),
}


def clamp(val: float, lo: float = -1.0, hi: float = 1.0) -> float:
    return lo if val < lo else (hi if val > hi else val)


def biquad_filter(samples: list[float], kind: str, freq_hz: float, q: float) -> list[float]:
    """Second-order biquad filter ('bandpass' or 'lowpass') with zero tonal oscillation."""
    w0 = 2.0 * math.pi * clamp(freq_hz, 40.0, SAMPLE_RATE * 0.45) / SAMPLE_RATE
    cos_w0 = math.cos(w0)
    alpha = math.sin(w0) / (2.0 * max(q, 0.35))

    if kind == "bandpass":
        b0, b1, b2 = alpha, 0.0, -alpha
    elif kind == "lowpass":
        b0 = (1.0 - cos_w0) * 0.5
        b1 = 1.0 - cos_w0
        b2 = (1.0 - cos_w0) * 0.5
    else:
        raise ValueError(f"Unsupported filter kind: {kind}")

    a0 = 1.0 + alpha
    a1 = -2.0 * cos_w0
    a2 = 1.0 - alpha

    inv_a0 = 1.0 / a0
    nb0, nb1, nb2 = b0 * inv_a0, b1 * inv_a0, b2 * inv_a0
    na1, na2 = a1 * inv_a0, a2 * inv_a0

    x1 = x2 = y1 = y2 = 0.0
    out = [0.0] * len(samples)
    for i, x0 in enumerate(samples):
        y0 = nb0 * x0 + nb1 * x1 + nb2 * x2 - na1 * y1 - na2 * y2
        x2, x1 = x1, x0
        y2, y1 = y1, y0
        out[i] = y0
    return out


def build_impact_excitation(
    n: int,
    rng: random.Random,
    bounce_ms: float,
    settle_ms: float,
    pre_amp: float,
    bounce_amp: float,
    settle_amp: float,
    decay_ms: float,
) -> list[float]:
    """Create multi-bounce stochastic impact bursts + tiny asymmetric air thump."""
    exc = [0.0] * n
    b_idx = int(round((bounce_ms / 1000.0) * SAMPLE_RATE))
    s_idx = int(round((settle_ms / 1000.0) * SAMPLE_RATE))
    decay_s = max(decay_ms / 1000.0, 0.001)

    for i in range(n):
        t = i / SAMPLE_RATE
        # Initial stem/bump micro-contact at t=0
        val = 0.0
        if t < 0.004:
            val += rng.uniform(-1.0, 1.0) * math.exp(-t / 0.0007) * pre_amp
        # Primary bottom-out impact + 0.6 ms asymmetric air displacement pulse
        if i >= b_idx:
            tb = (i - b_idx) / SAMPLE_RATE
            air = math.exp(-tb / 0.00055) * 0.45 if tb < 0.0025 else 0.0
            val += (rng.uniform(-1.0, 1.0) * math.exp(-tb / decay_s) + air) * bounce_amp
        # Secondary housing settle micro-bounce
        if i >= s_idx:
            ts = (i - s_idx) / SAMPLE_RATE
            val += rng.uniform(-1.0, 1.0) * math.exp(-ts / (decay_s * 0.72)) * settle_amp
        exc[i] = val
    return exc


def render_switch_sample(
    prof: SwitchProfile,
    spread: float = 1.0,
    dur_mult: float = 1.0,
    pan: float = 0.0,
    seed: int = 1,
) -> tuple[list[float], list[float]]:
    rng = random.Random(seed)
    dur_s = prof.dur_s * dur_mult
    n = int(round(dur_s * SAMPLE_RATE))

    exc = build_impact_excitation(
        n=n,
        rng=rng,
        bounce_ms=prof.bounce_ms,
        settle_ms=prof.settle_ms,
        pre_amp=prof.pre_amp,
        bounce_amp=prof.bounce_amp,
        settle_amp=prof.settle_amp,
        decay_ms=prof.decay_ms * dur_mult,
    )

    low = biquad_filter(exc, "bandpass", prof.thump_hz * spread, prof.thump_q)
    mid = biquad_filter(exc, "bandpass", prof.body_hz * spread, prof.body_q)
    hi = biquad_filter(exc, "bandpass", prof.snap_hz * spread, prof.snap_q)

    mixed = [
        math.tanh((prof.thump_amp * l_v + prof.body_amp * m_v + prof.snap_amp * h_v) * prof.drive)
        for l_v, m_v, h_v in zip(low, mid, hi)
    ]
    warm = biquad_filter(mixed, "lowpass", prof.lpf_hz * spread, 0.707)

    left = [0.0] * n
    right = [0.0] * n
    g_l = math.cos((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    g_r = math.sin((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    tail_len = min(0.008, dur_s * 0.24)

    for i, s in enumerate(warm):
        t = i / SAMPLE_RATE
        fade_in = 1.0 if t >= 0.0005 else 0.5 - 0.5 * math.cos(math.pi * t / 0.0005)
        fade_out = 1.0
        if t > dur_s - tail_len:
            rem = clamp((dur_s - t) / tail_len, 0.0, 1.0)
            fade_out = 0.5 - 0.5 * math.cos(math.pi * rem)
        out = s * fade_in * fade_out
        left[i] = out * g_l
        right[i] = out * g_r

    return left, right


def render_mouse_click() -> tuple[list[float], list[float]]:
    """Original 18 ms non-tonal tactile microswitch mouse click."""
    rng = random.Random(777)
    dur_s = 0.018
    n = int(round(dur_s * SAMPLE_RATE))
    exc = build_impact_excitation(
        n=n,
        rng=rng,
        bounce_ms=0.7,
        settle_ms=2.2,
        pre_amp=0.35,
        bounce_amp=1.0,
        settle_amp=0.22,
        decay_ms=2.2,
    )
    snap = biquad_filter(exc, "bandpass", 2850.0, 1.30)
    shell = biquad_filter(exc, "bandpass", 720.0, 0.90)
    mixed = [math.tanh((s_v * 1.15 + sh_v * 0.65) * 1.4) for s_v, sh_v in zip(snap, shell)]
    filtered = biquad_filter(mixed, "lowpass", 5800.0, 0.707)

    left = [0.0] * n
    right = [0.0] * n
    for i, s in enumerate(filtered):
        t = i / SAMPLE_RATE
        fade_in = 1.0 if t >= 0.0004 else 0.5 - 0.5 * math.cos(math.pi * t / 0.0004)
        rem = clamp((dur_s - t) / 0.004, 0.0, 1.0)
        fade_out = 0.5 - 0.5 * math.cos(math.pi * rem)
        out = s * fade_in * fade_out
        left[i] = out * 0.707
        right[i] = out * 0.707
    return left, right


def write_wav(path: str, left: list[float], right: list[float], target_peak: float) -> None:
    os.makedirs(os.path.dirname(path), exist_ok=True)
    peak = max(max((abs(x) for x in left), default=0.0), max((abs(x) for x in right), default=0.0))
    scale = (target_peak / peak) if peak > 1e-6 else 1.0
    frames = bytearray()
    for lv, rv in zip(left, right):
        il = int(round(clamp(lv * scale) * MAX_INT16))
        ir = int(round(clamp(rv * scale) * MAX_INT16))
        frames.extend(struct.pack("<hh", il, ir))

    with wave.open(path, "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(bytes(frames))


def build_config_json() -> dict:
    alpha_files = [f"key_{i:02d}.wav" for i in range(1, 9)]
    mappings: dict[str, str] = {
        "14": "backspace.wav",
        "111": "backspace.wav",
        "15": "tab.wav",
        "29": "tab.wav",
        "28": "enter.wav",
        "96": "enter.wav",
        "42": "shift.wav",
        "54": "shift.wav",
        "57": "space.wav",
        "58": "caps.wav",
        "125": "space.wav",
        "126": "space.wav",
    }
    standard_codes = (
        list(range(1, 14))
        + list(range(16, 28))
        + list(range(30, 42))
        + [43]
        + list(range(44, 54))
        + [55, 56]
        + list(range(59, 89))
        + [97, 98, 99, 100, 102, 103, 104, 105, 106, 107, 108, 109, 110]
    )
    for idx, code in enumerate(standard_codes):
        mappings[str(code)] = alpha_files[idx % len(alpha_files)]

    return {
        "defaults": alpha_files,
        "mappings": mappings,
    }


def generate_all() -> None:
    os.makedirs(SCRIPTS_PRESETS_DIR, exist_ok=True)
    os.makedirs(CONFIGS_PRESETS_DIR, exist_ok=True)

    cfg_data = build_config_json()
    key_variants = [
        ("key_01.wav", 1.00, 1.00, -0.05),
        ("key_02.wav", 1.02, 0.98, -0.03),
        ("key_03.wav", 0.98, 1.02, -0.01),
        ("key_04.wav", 1.03, 0.97, 0.00),
        ("key_05.wav", 0.97, 1.03, 0.01),
        ("key_06.wav", 1.01, 0.99, 0.03),
        ("key_07.wav", 0.99, 1.01, 0.04),
        ("key_08.wav", 1.04, 0.96, 0.05),
    ]
    specials = [
        ("space.wav", 0.80, 1.32, 0.00),
        ("enter.wav", 0.86, 1.22, 0.04),
        ("backspace.wav", 0.89, 1.15, 0.04),
        ("shift.wav", 0.91, 1.12, -0.03),
        ("tab.wav", 0.93, 1.08, -0.05),
        ("caps.wav", 0.92, 1.10, -0.05),
    ]

    for preset_idx, (name, prof) in enumerate(PROFILES.items()):
        out_dir = os.path.join(SCRIPTS_PRESETS_DIR, name)
        os.makedirs(out_dir, exist_ok=True)
        for v_idx, (fname, spread, d_mult, pan) in enumerate(key_variants + specials):
            l, r = render_switch_sample(
                prof,
                spread=spread,
                dur_mult=d_mult,
                pan=pan,
                seed=2000 + preset_idx * 100 + v_idx,
            )
            write_wav(os.path.join(out_dir, fname), l, r, prof.target_peak)

        with open(os.path.join(out_dir, "config.json"), "w", encoding="utf-8") as fh:
            json.dump(cfg_data, fh, indent=2)
            fh.write("\n")

        cfg_out_dir = os.path.join(CONFIGS_PRESETS_DIR, name)
        if os.path.exists(cfg_out_dir):
            shutil.rmtree(cfg_out_dir)
        shutil.copytree(out_dir, cfg_out_dir)
        print(f"Generated non-tonal preset '{name}' ({len(key_variants) + len(specials)} WAVs)")

    ml, mr = render_mouse_click()
    mouse_src = os.path.join(SCRIPTS_PRESETS_DIR, "mouse.wav")
    mouse_cfg = os.path.join(CONFIGS_CLICKCLICK_DIR, "mouse.wav")
    write_wav(mouse_src, ml, mr, 0.55)
    shutil.copy2(mouse_src, mouse_cfg)
    print("Generated non-tonal mouse.wav and synced configs/clickclick.")


if __name__ == "__main__":
    generate_all()
