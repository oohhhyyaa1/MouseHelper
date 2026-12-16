# MouseHelper

A tiny Windows tray app (Rust) for per-game mouse profiles. Made for cheap wireless
5-button mice (left, right, middle, plus two side buttons, 2.4 GHz dongle or Bluetooth)
used on a laptop in single player games. Any external mouse works.

Two programs, built from one project:

- `mousehelper.exe` is the tray app. It is always running, has no window, and uses a
  couple of MB of RAM and about 0% CPU. It owns the profiles and the mouse hook.
- `mousehelper-settings.exe` is the settings window (egui). The tray app opens it on
  demand. When you close it, its memory is freed, so the tray app stays tiny.

Profiles are switched by hand (side buttons or tray menu). There is no game detection.

![MouseHelper settings: a game profile](docs/screenshots/profile-full.png)

<table>
  <tr>
    <td><img src="docs/screenshots/mouse.png" alt="Your mouse page"></td>
    <td><img src="docs/screenshots/general.png" alt="General page"></td>
  </tr>
</table>

## Download

Get the latest zip from [Releases](https://github.com/oohhhyyaa1/MouseHelper/releases/latest),
extract it anywhere and run `mousehelper.exe`. Keep `mousehelper-settings.exe` in the same
folder. The exes are unsigned, so SmartScreen may warn on first run (More info, Run anyway).

## Releasing a new version

Bump `version` in `Cargo.toml`, commit, then push a tag:

```
git tag v0.2.0
git push origin v0.2.0
```

GitHub Actions (`.github/workflows/release.yml`) runs the tests, builds both exes and
publishes the zip as a release. Running the workflow by hand from the Actions tab builds
without releasing.

## Build (on your Windows PC)

1. Install Rust from https://rustup.rs (it will ask for the Visual Studio C++ Build Tools, say yes).
2. In this folder run:

       cargo build --release

3. Both programs are in `target\release\`. Keep them in the same folder:
   `mousehelper.exe` and `mousehelper-settings.exe`.
4. Run `mousehelper.exe`. A tray icon appears. Left click it to open settings, right click
   for the profile menu.
5. To start with Windows, press Win+R, type `shell:startup`, and put a shortcut to
   `mousehelper.exe` in that folder.

## Your mouse (made for cheap wireless mice on a laptop)

- Profiles apply only while your mouse is connected and is the one you are moving. Touch
  the touchpad or pull the dongle and your normal Windows settings come back; move the
  mouse and the profile is back instantly. (Windows has one pointer speed for every
  device, so this is how the touchpad keeps feeling normal.)
- "Your mouse" is any USB or Bluetooth mouse by default. In settings you can pin one exact
  mouse by its USB id (for example a dongle `3151:3020`).
- Click fix: worn switches on cheap mice "chatter" (one click turns into two, drags drop).
  Set a window of 20 to 30 ms and bounces inside it are ignored. Off by default. It adds
  that much delay to button releases only, and is skipped while buttons are swapped.
- The tray tooltip says `no mouse` or `touchpad` when the profile is paused.

## What a profile controls

- Pointer speed (1 to 20, 10 is the Windows default)
- Enhance pointer precision on or off (mouse acceleration)
- Aim slowdown: while right click is held, pointer speed drops to a lower value
- Double-click speed (ms), scroll lines per notch, swap left and right buttons
- What the two side buttons do, for a single press and for a double press:
  next or previous profile, sensitivity up or down, reset sensitivity, toggle aim slowdown

Default side buttons in game profiles: back = sensitivity down (double press: previous
profile), forward = sensitivity up (double press: next profile). The Desktop profile leaves
the side buttons alone so browser back and forward still work.

Settings are stored in `%APPDATA%\MouseHelper\config.json`. Everything is applied only for
the current Windows session. Closing the tray app, logging off or rebooting puts your normal
mouse settings back.

## Important limitation

This changes the Windows pointer speed. Games that read the mouse directly (raw input)
ignore that setting, so aim slowdown and sensitivity up or down may do nothing in those
games. Test each game. If a game ignores it, the fix is to scale mouse movement itself, which
needs a different approach (see "Next ideas").

## Project layout

    src/config.rs      profiles, button actions, load and save config.json
    src/input.rs       single press vs double press detection (pure logic, tested)
    src/device.rs      which mouse counts, touchpad vs mouse, click fix (pure logic, tested)
    src/engine.rs      active profile, sensitivity, aim slowdown state (pure logic, tested)
    src/win.rs         Windows calls (pointer speed, acceleration, double-click, scroll, swap)
    src/tray.rs        tray icon, hidden window, low-level mouse hook, message loop
    src/main.rs        entry point of the tray app
    src/bin/settings.rs  egui settings window (pages: profiles, your mouse, general)
    src/settings_theme.rs  its look: wine and coral palette, Segoe UI fonts, custom widgets
    src/settings_shot.rs   dev only: MOUSEHELPER_SHOT=out.png saves a screenshot and exits

`cargo test --lib` runs the logic tests (they run on any OS). Builds cleanly with
Rust 1.100 and the `windows` 0.101 crate, with no clippy warnings.

`cargo run --example list_mice` prints every mouse Windows sees and which ones count as
"your mouse" (handy when a new mouse is not picked up).

## Next ideas

- Scale mouse movement for raw input games (inject counter movement with SendInput)
- Per-profile hotkeys, small on-screen indicator for the current profile

## Icon

`assets/mousehelper.ico` is the egui logo from the eframe crate (MIT / Apache-2.0),
the same icon the settings window shows. `build.rs` embeds it into both programs with
the Windows SDK's `rc.exe`; the tray app loads it from its own resources.
