#!/usr/bin/env python3
"""Procedural generator for BalonixOS UI event sound effects.

Creates 15 warm, low-fatigue 48 kHz 16-bit stereo PCM WAV assets under
`events/balonix/` using only Python's standard library. All synthesized samples
are original works for BalonixOS (MPL-2.0 / CC0).
"""

import math
import os
import random
import struct
import wave

SAMPLE_RATE = 48000
MAX_INT16 = 32767

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
OUT_DIR = os.path.join(SCRIPT_DIR, "events", "balonix")


def clamp(val: float, lo: float = -1.0, hi: float = 1.0) -> float:
    return lo if val < lo else (hi if val > hi else val)


def env_perc(t: float, attack: float, decay: float, total: float) -> float:
    """Smooth exponential percussion/marimba envelope with click-free tail fade."""
    if t < 0.0 or t > total:
        return 0.0
    att = 1.0 if attack <= 0.0 or t >= attack else 0.5 - 0.5 * math.cos(math.pi * t / attack)
    dec = math.exp(-t / max(decay, 1e-4))
    tail_len = min(0.014, total * 0.22)
    tail = 1.0
    if tail_len > 0.0 and t > total - tail_len:
        rem = clamp((total - t) / tail_len, 0.0, 1.0)
        tail = 0.5 - 0.5 * math.cos(math.pi * rem)
    return att * dec * tail


def soft_tone(t: float, freq: float, harmonics: tuple[tuple[float, float], ...], decay: float) -> float:
    """Warm additive tone where upper harmonics decay faster than fundamental."""
    if t < 0.0:
        return 0.0
    out = 0.0
    for mult, amp in harmonics:
        h_decay = math.exp(-t / max(decay / (mult ** 1.15), 1e-4))
        out += amp * h_decay * math.sin(2.0 * math.pi * freq * mult * t)
    return out


def make_buffer(duration_s: float) -> tuple[list[float], list[float]]:
    n = int(round(duration_s * SAMPLE_RATE))
    return [0.0] * n, [0.0] * n


def add_note(
    left: list[float],
    right: list[float],
    start_s: float,
    dur_s: float,
    freq: float,
    amp: float,
    decay: float,
    attack: float = 0.004,
    pan: float = 0.0,
    harmonics: tuple[tuple[float, float], ...] = ((1.0, 1.0), (2.0, 0.24), (3.0, 0.07)),
) -> None:
    start_i = max(0, int(round(start_s * SAMPLE_RATE)))
    count = int(round(dur_s * SAMPLE_RATE))
    g_l = math.cos((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    g_r = math.sin((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    for i in range(count):
        idx = start_i + i
        if idx >= len(left):
            break
        t = i / SAMPLE_RATE
        e = env_perc(t, attack, decay, dur_s)
        s = soft_tone(t, freq, harmonics, decay) * e * amp
        left[idx] += s * g_l
        right[idx] += s * g_r


def add_sweep(
    left: list[float],
    right: list[float],
    start_s: float,
    dur_s: float,
    f0: float,
    f1: float,
    amp: float,
    decay: float,
    attack: float = 0.003,
    pan: float = 0.0,
    overtone: float = 0.14,
) -> None:
    start_i = max(0, int(round(start_s * SAMPLE_RATE)))
    count = int(round(dur_s * SAMPLE_RATE))
    g_l = math.cos((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    g_r = math.sin((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    phase = 0.0
    for i in range(count):
        idx = start_i + i
        if idx >= len(left):
            break
        t = i / SAMPLE_RATE
        u = t / max(dur_s, 1e-4)
        freq = f0 + (f1 - f0) * (1.0 - math.exp(-4.0 * u)) / (1.0 - math.exp(-4.0))
        phase += 2.0 * math.pi * freq / SAMPLE_RATE
        e = env_perc(t, attack, decay, dur_s)
        sig = (math.sin(phase) + overtone * math.sin(2.0 * phase) * math.exp(-t / (decay * 0.55))) * e * amp
        left[idx] += sig * g_l
        right[idx] += sig * g_r


def add_wood_tick(
    left: list[float],
    right: list[float],
    start_s: float,
    dur_s: float,
    freq: float,
    amp: float,
    decay: float,
    noise_amp: float = 0.08,
    pan: float = 0.0,
    seed: int = 42,
) -> None:
    rng = random.Random(seed)
    start_i = max(0, int(round(start_s * SAMPLE_RATE)))
    count = int(round(dur_s * SAMPLE_RATE))
    g_l = math.cos((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    g_r = math.sin((pan + 1.0) * math.pi * 0.25) * math.sqrt(2.0) * 0.5
    lp = 0.0
    for i in range(count):
        idx = start_i + i
        if idx >= len(left):
            break
        t = i / SAMPLE_RATE
        e = env_perc(t, 0.0012, decay, dur_s)
        body = (
            math.sin(2.0 * math.pi * freq * t)
            + 0.35 * math.sin(2.0 * math.pi * (freq * 1.52) * t) * math.exp(-t / (decay * 0.4))
        )
        white = rng.uniform(-1.0, 1.0)
        lp = lp * 0.65 + white * 0.35
        click_env = math.exp(-t / 0.0022)
        s = (body * e + lp * noise_amp * click_env) * amp
        left[idx] += s * g_l
        right[idx] += s * g_r


def write_wav(name: str, left: list[float], right: list[float], target_peak: float) -> None:
    os.makedirs(OUT_DIR, exist_ok=True)
    peak = max(max((abs(x) for x in left), default=0.0), max((abs(x) for x in right), default=0.0))
    scale = (target_peak / peak) if peak > 1e-6 else 1.0
    frames = bytearray()
    for l_val, r_val in zip(left, right):
        il = int(round(clamp(l_val * scale) * MAX_INT16))
        ir = int(round(clamp(r_val * scale) * MAX_INT16))
        frames.extend(struct.pack("<hh", il, ir))

    path = os.path.join(OUT_DIR, f"{name}.wav")
    with wave.open(path, "wb") as wf:
        wf.setnchannels(2)
        wf.setsampwidth(2)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(bytes(frames))


def build_all() -> list[str]:
    # 1. notif.wav (~220 ms): gentle warm ascending two-note marimba interval (F5 -> C6)
    l, r = make_buffer(0.220)
    add_note(l, r, 0.000, 0.135, 698.46, 0.80, 0.055, attack=0.004, pan=-0.08)
    add_note(l, r, 0.072, 0.148, 1046.50, 0.90, 0.068, attack=0.004, pan=0.08)
    write_wav("notif", l, r, 0.36)

    # 2. notif_urgent.wav (~280 ms): clear warm three-note pulse (F5 -> A5 -> C6)
    l, r = make_buffer(0.280)
    add_note(l, r, 0.000, 0.115, 698.46, 0.78, 0.045, attack=0.003, pan=-0.10)
    add_note(l, r, 0.068, 0.125, 880.00, 0.85, 0.052, attack=0.003, pan=0.00)
    add_note(l, r, 0.136, 0.144, 1046.50, 0.96, 0.070, attack=0.004, pan=0.10)
    write_wav("notif_urgent", l, r, 0.44)

    # 3. pill_open.wav (~75 ms): subtle soft tactile rising wood/air pop (~280 -> 460 Hz)
    l, r = make_buffer(0.075)
    add_sweep(l, r, 0.000, 0.075, 280.0, 460.0, 0.85, 0.024, attack=0.003, pan=0.0, overtone=0.12)
    write_wav("pill_open", l, r, 0.28)

    # 4. pill_close.wav (~65 ms): complementary soft downward settle (~420 -> 250 Hz)
    l, r = make_buffer(0.065)
    add_sweep(l, r, 0.000, 0.065, 420.0, 250.0, 0.80, 0.021, attack=0.003, pan=0.0, overtone=0.10)
    write_wav("pill_close", l, r, 0.26)

    # 5. radial_open.wav (~110 ms): smooth organic warm chordal bloom
    l, r = make_buffer(0.110)
    add_note(l, r, 0.000, 0.105, 392.00, 0.65, 0.042, attack=0.008, pan=-0.12)
    add_note(l, r, 0.012, 0.098, 587.33, 0.55, 0.040, attack=0.008, pan=0.12)
    add_sweep(l, r, 0.000, 0.090, 260.0, 440.0, 0.45, 0.030, attack=0.006, pan=0.0)
    write_wav("radial_open", l, r, 0.30)

    # 6. radial_close.wav (~80 ms): gentle downward settle
    l, r = make_buffer(0.080)
    add_note(l, r, 0.000, 0.078, 493.88, 0.55, 0.028, attack=0.004, pan=0.08)
    add_sweep(l, r, 0.004, 0.076, 390.0, 220.0, 0.65, 0.024, attack=0.004, pan=-0.05)
    write_wav("radial_close", l, r, 0.28)

    # 7. radial_select.wav (~45 ms): crisp, muted tactile wooden tick (~900 Hz)
    l, r = make_buffer(0.045)
    add_wood_tick(l, r, 0.000, 0.045, 900.0, 0.90, 0.011, noise_amp=0.06, seed=101)
    write_wav("radial_select", l, r, 0.32)

    # 8. volume_tick.wav (~32 ms): very soft waterdrop/wood pip (~520 Hz)
    l, r = make_buffer(0.032)
    add_sweep(l, r, 0.000, 0.032, 480.0, 560.0, 0.90, 0.009, attack=0.002, overtone=0.06)
    write_wav("volume_tick", l, r, 0.26)

    # 9. dnd_on.wav (~140 ms): soft descending two-tone hush (C5 -> G4)
    l, r = make_buffer(0.140)
    add_note(l, r, 0.000, 0.085, 523.25, 0.78, 0.036, attack=0.004, pan=0.06, harmonics=((1.0, 1.0), (2.0, 0.14)))
    add_note(l, r, 0.052, 0.088, 392.00, 0.82, 0.042, attack=0.004, pan=-0.06, harmonics=((1.0, 1.0), (2.0, 0.12)))
    write_wav("dnd_on", l, r, 0.32)

    # 10. dnd_off.wav (~140 ms): soft ascending two-tone wake (G4 -> C5)
    l, r = make_buffer(0.140)
    add_note(l, r, 0.000, 0.085, 392.00, 0.76, 0.036, attack=0.004, pan=-0.06, harmonics=((1.0, 1.0), (2.0, 0.16)))
    add_note(l, r, 0.052, 0.088, 523.25, 0.85, 0.042, attack=0.004, pan=0.06, harmonics=((1.0, 1.0), (2.0, 0.18)))
    write_wav("dnd_off", l, r, 0.34)

    # 11. screenshot.wav (~110 ms): subtle mechanical double-curtain shutter micro-click
    l, r = make_buffer(0.110)
    add_wood_tick(l, r, 0.000, 0.035, 1320.0, 0.85, 0.007, noise_amp=0.14, pan=-0.08, seed=201)
    add_wood_tick(l, r, 0.032, 0.055, 980.0, 0.95, 0.011, noise_amp=0.12, pan=0.08, seed=202)
    write_wav("screenshot", l, r, 0.38)

    # 12. toggle_on.wav (~50 ms): gentle bright tactile switch tick
    l, r = make_buffer(0.050)
    add_wood_tick(l, r, 0.000, 0.050, 1080.0, 0.85, 0.011, noise_amp=0.05, seed=301)
    add_note(l, r, 0.004, 0.046, 784.0, 0.45, 0.014, attack=0.002)
    write_wav("toggle_on", l, r, 0.31)

    # 13. toggle_off.wav (~50 ms): gentle softer lower switch tick
    l, r = make_buffer(0.050)
    add_wood_tick(l, r, 0.000, 0.050, 720.0, 0.85, 0.011, noise_amp=0.04, seed=302)
    add_note(l, r, 0.004, 0.046, 523.25, 0.40, 0.014, attack=0.002)
    write_wav("toggle_off", l, r, 0.28)

    # 14. balo_done.wav (~200 ms): calm warm two-note completion resonance (D5 -> A5)
    l, r = make_buffer(0.200)
    add_note(l, r, 0.000, 0.120, 587.33, 0.78, 0.050, attack=0.004, pan=-0.07)
    add_note(l, r, 0.068, 0.132, 880.00, 0.90, 0.062, attack=0.004, pan=0.07)
    write_wav("balo_done", l, r, 0.35)

    # 15. error.wav (~160 ms): soft muted low wooden double-thud (G3 -> F3)
    l, r = make_buffer(0.160)
    add_note(l, r, 0.000, 0.080, 196.00, 0.88, 0.028, attack=0.003, pan=-0.05, harmonics=((1.0, 1.0), (2.0, 0.30), (3.0, 0.08)))
    add_note(l, r, 0.064, 0.096, 174.61, 0.92, 0.034, attack=0.003, pan=0.05, harmonics=((1.0, 1.0), (2.0, 0.28), (3.0, 0.07)))
    write_wav("error", l, r, 0.42)

    return sorted(f for f in os.listdir(OUT_DIR) if f.endswith(".wav"))


if __name__ == "__main__":
    generated = build_all()
    print(f"Generated {len(generated)} BalonixOS UI event sounds in {OUT_DIR}:")
    for fname in generated:
        print(f"  - {fname}")
