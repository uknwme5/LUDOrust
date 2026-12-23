<p align="center">
  <img src="docs/icon.png" width="132" alt="LUDOrust icon">
</p>

<h1 align="center">LUDOrust</h1>

<p align="center">
  <b>A polished classic Ludo board game written from scratch in pure Rust.</b><br>
  No game engine, no UI toolkit, no third-party crates — just Rust, a software renderer and a little bit of math.
</p>

<p align="center">
  <a href="https://github.com/uknwme5/LUDOrust/releases/latest"><img alt="Download APK" src="https://img.shields.io/badge/Android-APK%20download-3DDC84?logo=android&logoColor=white"></a>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-100%25-B7410E?logo=rust&logoColor=white">
  <img alt="Android 7.0+" src="https://img.shields.io/badge/Android-7.0%2B-3DDC84?logo=android&logoColor=white">
  <img alt="License MIT" src="https://img.shields.io/badge/License-MIT-blue">
</p>

---

## Install on Android

1. Download **`LUDOrust-v1.1.1.apk`** from the [Releases page](https://github.com/uknwme5/LUDOrust/releases/latest).
2. Open the file on your phone and allow installing from this source when prompted.
3. Launch **LUDOrust** from your app drawer.

| | |
|---|---|
| **Package** | `com.uknwme5.ludorust` |
| **Requires** | Android 7.0 (API 24) or newer, arm64-v8a device |
| **Size** | 1.29 MB |
| **Built for** | Android 15 (target SDK 35), 16 KB page compatible |
| **Signed** | APK Signature Scheme v2 + v3 |

> Prefer the command line? `adb install LUDOrust-v1.1.1.apk` works too.

## Screenshots

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/menu.png" width="230" alt="Main menu (vs CPU)"><br><sub><b>vs CPU setup</b> — 1v1, 4P FFA, or 2v2</sub></td>
    <td align="center"><img src="docs/screenshots/menu_pass.png" width="230" alt="Main menu (Pass & Play)"><br><sub><b>Pass & Play setup</b> — 2P, 3P, 4P, or 2v2</sub></td>
    <td align="center"><img src="docs/screenshots/game_2v2_roll.png" width="230" alt="2v2 tumbling die"><br><sub><b>2v2 Dual-Control</b> — tumbling 3D die & team tags</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/game_1v1.png" width="230" alt="1v1 mode"><br><sub><b>1v1 opposite corners</b> — inactive yards dimmed</sub></td>
    <td align="center"><img src="docs/screenshots/pause.png" width="230" alt="Pause menu"><br><sub><b>Pause</b> — resume, restart, sound toggle, quit</sub></td>
    <td align="center"><img src="docs/screenshots/game_over.png" width="230" alt="Victory screen"><br><sub><b>Victory</b> — confetti for the winner</sub></td>
  </tr>
</table>

All screenshots are rendered by the game's own renderer (see [`src/bin/preview.rs`](src/bin/preview.rs)).

## Features

- **Classic Ludo, properly implemented** — 4 players × 4 tokens, 52-square loop, 5-square home column and an exact roll needed to finish.
- **vs CPU modes**
  - **1v1** — you (Red) vs 1 CPU (Yellow) on opposite corners.
  - **4P FFA** — you (Red) vs 3 CPUs in a classic free-for-all.
  - **2v2 Dual-Control** — you control Red + Yellow (8 tokens) vs CPU controlling Green + Blue (8 tokens); teammates cannot capture each other.
- **Pass & Play modes**
  - **2 Players** — 1v1 on opposite corners (Red vs Yellow).
  - **3 Players** — Red, Green & Yellow.
  - **4 Players** — free-for-all across all four corners.
  - **2v2 Dual-Control** — 2 human players, each controlling 2 opposite colors (8 tokens).
- **Three CPU levels** — Easy often plays a random legal move; Normal picks strong moves with a little noise; Hard always plays the best-scoring move. The evaluation is team-aware and weighs captures, entering from the yard, finishing, safe squares and threats from opponents' tokens within striking distance.
- **Fast Action Dice (toggleable, ON by default)** — switch between dynamic fast-paced dice and pure Classic Fair RNG from either the main menu or pause overlay (applies identically to humans and CPUs, while respecting the triple-six forfeit rule):
  - **Unlock pity-timer** (ONLY when all 4 tokens are locked in the yard): ramps `40% → 60% → 80% → 100%` chance to roll a 6; resets immediately once a 6 is rolled or any token leaves the yard.
  - **Mid-game pacing** (once 1+ token is out): uniform 1–6 on rolls 1–3, then gently ramps on rolls 4–8 without a 6 (guaranteed by roll 8).
  - **Capture boost**: when 1–6 tiles behind a vulnerable opponent token on the shared track, 45% chance to roll a valid capture distance.
- **Synthesized sound effects** — zero bloated audio files; crisp procedural PCM audio via OpenSL ES for dice rolls, ascending tile hops, captures, reaching home, win fanfare and UI taps, with a mute/unmute toggle on both the main menu and pause overlay.
- **Smooth animations (~60 fps)**
  - Tile-by-tile parabolic token hops (including rolls of 1) with dynamic ground shadows and capture burst rings.
  - Quick dice roll tumble/spin animation with damped bounce and settle pop.
  - Safe-square stars, glowing move hints, destination markers, status toasts and victory confetti.
- **Thoughtful on a phone**
  - Fullscreen portrait layout with bottom safe-area padding so footer text clears Android gesture navigation bars.
  - Generous touch targets; the whole control card rolls the die.
  - The back button pauses, resumes, or exits from the menu.
  - Games auto-pause when the app goes to the background; timers and audio freeze and resume cleanly.
- **Tiny and dependency-free** — a single 997 KB native library, no Java/Kotlin code, no third-party crates, no audio files, no network permissions.

## How to play

| Rule | Details |
|---|---|
| **Getting out** | Roll a **6** to move a token from your yard onto your coloured start square. |
| **Moving** | Roll the die, then tap a glowing token (or its highlighted destination). If only one move is possible, it is played for you. |
| **Rolling again** | You get another roll after a **6**, after **capturing** an opponent, and after bringing a token **home**. |
| **Three sixes** | Three 6s in a row forfeit the rest of your turn. |
| **Capturing** | Landing on a square occupied by an opponent sends that token back to its yard and grants another roll. |
| **Safe squares** | Coloured start squares and star squares (8 in total) are safe — tokens there cannot be captured. There is no blockading. |
| **Home column** | After a full lap, a token turns into its coloured home column of five squares. |
| **Finishing** | An exact roll is required to land on the centre finish. If the roll overshoots, that token cannot move. |
| **Winning** | The first player to bring all four tokens home wins. |

A quick tip: the **MENU** button (or the back button) pauses the game at any time, even during CPU turns.

## Building from source

### Requirements

- **Rust** (stable; developed with 1.100) and Cargo. The crate builds on any desktop OS for the preview tool.
- For the Android APK:
  - the `aarch64-linux-android` Rust target and linker,
  - `aapt2` and `apksigner` from Android build-tools (on Termux: `pkg install aapt2 apksigner openjdk-17`),
  - an Android platform `android.jar` (the build script defaults to a copy in `~/.cache/android-sdk/platform-35/android-35/` — override with `ANDROID_JAR=...`),
  - a signing keystore.

### Preview / tests on any machine

```sh
cargo test --lib                              # 39 unit tests (rules, AI, dice, audio, app flow)
cargo run --release --bin preview -- docs/screenshots   # render the screens as PPM images
```

### Build the APK

```sh
# One-time: create a signing key (keep the password file private!)
mkdir -p ~/.android
python3 -c "import secrets; print(secrets.token_urlsafe(24))" > ~/.android/ludorust.keystore.pass
chmod 600 ~/.android/ludorust.keystore.pass
LUDO_PASS="$(cat ~/.android/ludorust.keystore.pass)"
keytool -genkeypair -keystore ~/.android/ludorust.keystore -storetype PKCS12 \
  -alias ludorust -keyalg RSA -keysize 3072 -validity 10950 \
  -storepass:env LUDO_PASS -keypass:env LUDO_PASS \
  -dname "CN=LUDOrust, OU=Games, O=uknwme5, C=US"

# Build, align, sign and verify
./scripts/build_apk.sh
# -> dist/LUDOrust-v1.1.1.apk
```

The build script does everything without Gradle or Android Studio:

1. `cargo build --release --lib` → `target/release/libludo.so` (16 KB-aligned ELF segments)
2. `aapt2 compile` + `aapt2 link` → resources + binary manifest
3. `scripts/zipalign.py` → adds `lib/arm64-v8a/libludo.so` stored uncompressed on a 16 KB boundary
4. `apksigner sign` (v2 + v3) and `apksigner verify`

If you use a different keystore, set `LUDO_KEYSTORE`, `LUDO_KEY_ALIAS` and `LUDO_KEYSTORE_PASS_FILE`.

## How it works

LUDOrust is deliberately old-school in the best way: one Rust shared library, one thread, one framebuffer.

```
┌──────────────────── Android UI thread ────────────────────┐
│  android.app.NativeActivity (framework, no Java code)      │
│  calls ANativeActivity_onCreate in libludo.so              │
└───────────────┬───────────────────────────────────────────┘
                │ lifecycle callbacks (blocking handshake, like android_native_app_glue)
┌───────────────▼───────────────────────────────────────────┐
│                    ludo-main thread                        │
│  ALooper + AInputQueue ──► App state machine ──► Canvas    │
│  (touch / back keys)        (game, AI, timers)   (RGBA8)   │
│                                                    │       │
│                       ANativeWindow_lock/unlockAndPost ────┼──► SurfaceFlinger
└────────────────────────────────────────────────────────────┘
```

- **Game core (`src/game.rs`)** — a pure rules engine on a 15×15 grid. Tokens are stored as an `i8` progress value: `-1` yard, `0..=50` shared track, `51..=55` home column, `56` home. Fully unit-tested.
- **AI (`src/ai.rs`)** — one-ply heuristic scoring shared by all three difficulty levels, which differ in how much randomness they add. Candidate moves are simulated on a cloned game state, so captures, extra turns and finishing are evaluated exactly.
- **Application flow (`src/app.rs`)** — a small state machine for the menu and game phases (`Roll → Rolling → Choose → Moving → Settle`), AI and animation timers, hop paths, confetti, hit testing and pause/suspend handling.
- **Software renderer (`src/render.rs`)** — SDF-based anti-aliased shapes (rounded rectangles, circles, rings, gradients, polygons, soft shadows, radial glows) with fixed-point blending on the opaque hot paths.
- **UI (`src/ui.rs`)** — every screen is drawn procedurally. Static layers are baked once into cached canvases: both backgrounds (including the board shadow and idle player cards), the board artwork, four per-player control panels and the modal overlay frames. A typical game frame is just a few cached blits plus the tokens and text.
- **Typography (`src/text.rs`, `src/text_atlas.rs`)** — Poppins glyphs are pre-rasterised into an alpha atlas (`assets/text_alpha.bin`, generated by `tools/gen_text_atlas.py`) and drawn with tight bounding boxes, alignment and optional drop shadows. No font parsing at runtime.
- **Android backend (`src/platform.rs`)** — pure NDK FFI: `ANativeActivity` callbacks, `ALooper`, `AInputQueue`, `ANativeWindow`. Rendering happens at a logical width of 720 px; the buffer height follows the window aspect ratio and the compositor scales it to the display. Touch coordinates are mapped through the same window dimensions, so hit testing stays pixel-accurate at any resolution.
- **Frame pacing** — animated screens render at ~30 fps; static menus and overlays only redraw on demand, so the game sips battery when idle.

### Why no Java, Gradle or crates?

Because it is more fun — and it keeps the APK tiny and the build reproducible with nothing but `cargo`, `aapt2` and `apksigner`. The app has zero dependencies in `Cargo.toml`.

## Project layout

```
LUDOrust/
├── android/                 # AndroidManifest.xml, theme, launcher icons
│   └── res/
├── assets/
│   ├── fonts/               # Poppins TTFs + OFL licence (build-time only)
│   └── text_alpha.bin       # Pre-rasterised glyph atlas
├── docs/
│   ├── icon.png
│   └── screenshots/         # Renderer output used in this README
├── scripts/
│   ├── build_apk.sh         # cargo → aapt2 → zipalign → apksigner
│   └── zipalign.py          # Dependency-free 16 KB zip aligner
├── src/
│   ├── ai.rs                # CPU opponents (team-aware)
│   ├── app.rs               # Screens, modes, phases, timers, audio queue, input
│   ├── audio.rs             # Procedural PCM sound effect synthesizer & mixer
│   ├── audio_android.rs     # OpenSL ES audio backend for Android
│   ├── game.rs              # Ludo rules engine
│   ├── platform.rs          # Android NativeActivity backend (NDK FFI)
│   ├── render.rs            # Software rasteriser
│   ├── rng.rs               # SplitMix64 dice RNG
│   ├── text.rs              # Text layout & drawing
│   ├── text_atlas.rs        # Glyph metrics/bitmaps (generated)
│   ├── theme.rs             # Colours and names
│   ├── ui.rs                # Layout and all screen drawing
│   └── bin/preview.rs       # Renders screenshots without Android
├── tools/
│   ├── gen_text_atlas.py    # Rebuilds the glyph atlas from the fonts
│   ├── make_icons.py        # Generates the launcher icons
│   └── android_smoke.rs     # On-device smoke harness for platform.rs
├── Cargo.toml               # Zero dependencies
└── LICENSE
```

## Testing

- **`cargo test --lib`** — 39 tests covering movement, captures, safe squares, home columns, exact-roll finishing, triple sixes, 1v1/3P/2v2 modes, team wins & friendly-fire protection, Fast Action Dice pity-timer/pacing/capture-boost rules & Classic toggle, synthesized audio bounds, mute toggling, roll-of-1 hop animation paths, AI move selection, pause/resume timing and full CPU-vs-CPU games.
- **`tools/android_smoke.rs`** — an on-device harness that loads the real `libludo.so`, stubs the `ANativeWindow`/`AInputQueue`/`ANativeActivity_finish` calls and drives the actual game thread: startup handshake, first frame, touches, back key, pause/resume, background/foreground cycles and destroy. It verifies, among other things, that the menu frame produced through the Android path is pixel-identical to the preview screenshot and that quitting to the menu restores that frame exactly.

## Credits

- Typeface: [Poppins](https://fonts.google.com/specimen/Poppins) by Indian Type Foundry, licensed under the SIL Open Font License 1.1 (see [`assets/fonts/OFL.txt`](assets/fonts/OFL.txt)).
- Everything else — code, renderer, UI, icons — was written for this project.

## License

[MIT](LICENSE) © 2026 uknwme5
