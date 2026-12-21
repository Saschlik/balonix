# ADR-0003: mpv uosc Pre-Built Binaries (18 MB Tracked)

**Status**: 🟡 Pending decision · **Date**: 2026-06-18 · **Author**: Sascha (with Hermes)

---

## Context

`configs/mpv/scripts/uosc/bin/` contains three pre-built binaries tracked
in git:

```
ziggy-darwin        5.8 MB
ziggy-linux         5.6 MB
ziggy-windows.exe   5.8 MB
```

**Total: ~17.2 MB.**

These are ziggy — uosc's helper that handles native dialogs (open file,
save file, error dialogs) without bundling GTK/Qt. They're fetched from
[uosc releases](https://github.com/tomasklaen/uosc/releases) and dropped
into the mpv scripts directory.

### Why is this a problem?

1. **Bloat** — every clone pulls 17 MB of binaries that almost no
   Balonix user runs (most don't use uosc's native dialogs)
2. **Architecture coupling** — `ziggy-linux` is built for x86_64;
   Balonix runs on multiple architectures in theory
3. **License** — ziggy is MIT, attribution OK, but binaries in git are
   a recurring audit nuisance
4. **Updates** — when uosc ships a new ziggy, every Balonix user must
   pull a commit to update (or fork)

### Why is this NOT already fixed?

- Removing ziggy without a replacement breaks uosc's native dialog
  (open file picker)
- mpv itself is provided by Nix (see `system/modules/desktop/desktop-tools.nix`)
- We could patch uosc to not need ziggy, but that's an upstream change
- We could use mpv's built-in console instead (uglier UX)

## Decision (proposed)

**Keep the binaries tracked, but document and isolate them.**

### Rationale

- The cost of removal (broken UX) exceeds the cost of bloat (17 MB)
- The binaries are small enough that .gitattributes LFS isn't justified
- They're versioned in git history, which IS the right tool for binaries
- Adding `.gitattributes` to mark them as binary prevents merge
  conflicts on the assumption that they're never edited

### Implementation

Add `.gitattributes`:
```
configs/mpv/scripts/uosc/bin/* binary
```

This tells git to treat the files as binary (no diff, no merge, no
EOL normalization). Already the implicit default for `.exe` but
explicit for the others.

Document in `configs/mpv/README.md` (would need to be created) why
these are tracked.

### Future: when to revisit

- If Balonix repo size becomes a real concern (clone times > 30s on
  slow networks): convert to git-lfs or git-submodule
- If uosc upstream adds a "no-ziggy" mode: remove binaries + update
  config to disable native dialogs
- If mpv package in nixpkgs ships with ziggy bundled: configure uosc
  to use the nixpkgs-bundled one (symlink, no commit)

## Consequences

### Positive (chosen path)

- No UX regression
- Binaries versioned with code (atomic update)
- `.gitattributes` clarifies intent for future contributors
- 17 MB clone overhead is acceptable for a desktop dotfiles repo

### Negative (chosen path)

- Repo stays 17 MB larger than necessary
- Auditors will keep flagging this
- Cross-arch users (ARM, RISC-V) pull a binary they can't run

### Alternative considered: git-submodule

```bash
git submodule add https://github.com/tomasklaen/uosc configs/mpv/scripts/uosc
```

Pros: smaller clone, automatic upstream updates.
Cons: requires network on first clone, more complex maintenance,
breaks `nix flake check` if submodule isn't initialized.

**Rejected** for now: adds friction to the install path
(`scripts/install_balonix.sh` would need `--recurse-submodules`).

### Alternative considered: remove + disable native dialogs

Edit `configs/mpv/input.conf`:
```
# uosc native dialogs disabled — no ziggy binary
script-opts=uosc.lua-main=~/.config/mpv/scripts/uosc/main.lua
```

Then `rm -rf configs/mpv/scripts/uosc/bin/`.

Pros: 17 MB saved, simpler repo.
Cons: open-file picker in uosc falls back to mpv console (less polish).

**Rejected** for now: UX regression is visible.

## Open Questions

1. **Do we want to revisit git-submodule when the user has 2+ machines?**
   Answer: yes if clone time becomes noticeable.

2. **Should we add a Nix-managed ziggy?**
   The Nix package `pkgs.uosc` exists (or could). If the user's
   desktop-tools.nix installs `pkgs.uosc`, it could symlink the bin/
   directory from the nix store, eliminating the tracked copy.
   Need to verify: does `pkgs.uosc` ship the bin/ directory?

3. **Should we remove ziggy-windows.exe entirely?**
   Balonix runs Niri (Linux/Wayland). Windows binaries serve no one.
   Removing saves 5.8 MB and is a no-op for actual users.
   **Decision: keep it for now** — the uosc upstream ships them as a
   set, partial-removal would diverge from upstream.

## References

- `configs/mpv/scripts/uosc/bin/` — the binaries in question
- `configs/mpv/input.conf` — uosc invocation
- `configs/mpv/mpv.conf` — mpv config (uosc auto-loads from scripts/)
- [uosc ziggy docs](https://github.com/tomasklaen/uosc#features)