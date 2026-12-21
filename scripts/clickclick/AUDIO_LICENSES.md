# 🎵 ClickClick — Audio Assets & Licensing

All keyboard switch presets, mouse click samples, and desktop UI event sounds included in **ClickClick** are **100 % original procedural syntheses** created specifically for **BalonixOS**.
There are **no** third-party recordings, YouTube extracts, or proprietary audio samples in this repository.

---

## 1. Summary Table

| Sound Pack / Asset | Type / Character | Generator / Origin | License | Author |
|---|---|---|---|---|
| `presets/balonix_cream` | Warm Marbly POM/PBT Thock (14 WAVs) | Original physical-modeling synthesis (`generate_key_presets.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |
| `presets/balonix_thock` | Deep, Muted Linear Thock (14 WAVs) | Original physical-modeling synthesis (`generate_key_presets.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |
| `presets/balonix_tactile` | Crisp Two-Stage Tactile Bump (14 WAVs) | Original physical-modeling synthesis (`generate_key_presets.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |
| `presets/balonix_clicky` | Snappy Mechanical Click-Jacket (14 WAVs) | Original physical-modeling synthesis (`generate_key_presets.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |
| `presets/mouse.wav` | Clean Tactile Microswitch Click (22 ms) | Original physical-modeling synthesis (`generate_key_presets.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |
| `events/balonix/*.wav` | BalonixOS Desktop UI Event Sounds (15 WAVs) | Original procedural synthesis (`generate_ui_sounds.py`) | **MPL-2.0 / CC0** | Aleksander Sebalo (`@Saschlik`) / BalonixOS |

---

## 2. Reproducibility

Every `.wav` asset can be audited and regenerated deterministically from source using Python's standard library:

```bash
python3 scripts/clickclick/generate_key_presets.py
python3 scripts/clickclick/generate_ui_sounds.py
```

---

## 3. Licensing (Dual Choice: MPL-2.0 or CC0 1.0)

* **Engine & Generator Scripts:** [Mozilla Public License 2.0 (MPL-2.0)](https://www.mozilla.org/en-US/MPL/2.0/)
* **Generated Audio Assets (`presets/*.wav`, `events/balonix/*.wav`):** Dedicated to the Public Domain under **CC0 1.0 Universal** (or optionally usable under **MPL-2.0** alongside ClickClick).
