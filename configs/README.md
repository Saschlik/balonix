# 🎨 `configs/` — Shared Dotfiles & Desktop UI (Level 3)

> **Zweck:** Enthält die versionskontrollierten **Dotfiles und UI-Komponenten** der BalonixOS-Desktopumgebung.
> **Level:** Level 3 (User Space / Experience).

---

## 🔗 Wie `configs/` funktioniert

Home Manager verknüpft diese Ordner per deklarativem Symlink (`mkOutOfStoreSymlink`) direkt in das Home-Verzeichnis des aktiven Benutzers (`~/.config/`):

```
configs/astal/       ──(Symlink)──>  ~/.config/astal/
configs/niri/        ──(Symlink)──>  ~/.config/niri/
configs/ghostty/     ──(Symlink)──>  ~/.config/ghostty/
configs/matugen/     ──(Symlink)──>  ~/.config/matugen/
configs/yazi/        ──(Symlink)──>  ~/.config/yazi/
configs/btop/        ──(Symlink)──>  ~/.config/btop/
configs/fastfetch/   ──(Symlink)──>  ~/.config/fastfetch/
```

---

## 🧭 Leitfaden für AI-Agenten (Wann bearbeite ich was hier?)

| Was soll geändert werden? | Richtiger Unterordner |
|---|---|
| **Top-Bar, Pillbar, Widgets, Dynamic Island, Launcher** | [`astal/`](astal/) (AGS/Astal GTK4 + TypeScript) |
| **Compositor-Regeln, Fensterradius, Animationen, Layout** | [`niri/source/`](niri/source/) (`window-rules.kdl`, `layout.kdl`, `animations.kdl`) |
| **Material 3 Farbschema-Templates & Theme-Generierung** | [`matugen/`](matugen/) (Templates für Apps) |
| **Terminal-Emulator (Ghostty)** | [`ghostty/`](ghostty/) (`config`) |
| **Dateimanager (Yazi / Thunar)** | [`yazi/`](yazi/) |
| **System-Schriftart** | [`font.conf`](font.conf) |

---

## ⚠️ Wichtige Symlink-Warnung in `configs/niri/source/`

> [!IMPORTANT]
> Folgende drei Dateien in `configs/niri/source/` sind **Symlinks auf das private Host-Repo (`~/balonix-personal/settings/`)**:
> * `configs/niri/source/keybinds.kdl` -> `~/balonix-personal/settings/keybinds.kdl`
> * `configs/niri/source/input.kdl` -> `~/balonix-personal/settings/input.kdl`
> * `configs/niri/source/monitors.kdl` -> `~/balonix-personal/settings/monitors.kdl`
> *(Die generischen Installations-Vorlagen liegen in `config-templates/*.example`.)*
> 
> **Ersetze oder lösche niemals diese Symlinks!** Bearbeite stattdessen die Quelldateien direkt in `~/balonix-personal/settings/`.
