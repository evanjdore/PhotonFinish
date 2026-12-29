# Photon Finish — build plan

A simple, friendly program for running a Comgrow Comgo Z1 laser engraver.
Built for people who found LaserGRBL too complicated.

## What "done" looks like

Someone who has never used laser software can open Photon Finish, pick a
picture, answer three plain questions, and get a good engraving — without
ever seeing the words G-code, baud, S-value, dithering or M4.

## The seven screens

The whole app is one path with a Back and a Next button. The step names across
the top are buttons too: any step already reached can be opened directly, and
nothing chosen is lost by going back. A step that cannot be opened says why.
Leaving a screen is blocked while the engraver is engraving or tracing an outline.

| # | Screen | What the person does | What the app does behind it |
|---|---|---|---|
| 1 | **Pick** | Chooses a photo, a ready-made design (SVG), or a saved project; can also open "See and move the engraver" | Loads the picture; keeps its original file for saving |
| 2 | **Style** | Taps one of the previews: Photo, Sketch, Bold, Outline | Works out each style side by side |
| 3 | **Appearance** | Fine-tunes the chosen style on a large preview and sets the size | Per style: Photo lighter/darker, contrast; Bold black/white cut-off; Outline how many lines and specks left out; Sketch amount of detail and lighter/darker; remove background for photos. Size is typed as width or height, always in the picture's true proportions, in cm or inches (kept in mm) |
| 4 | **Material** | Taps what they're engraving on and which laser is fitted | Looks up speed and power from the Comgo Z1 tables |
| 5 | **Place** | Moves the laser head over the piece (Home, Set home, arrows, typed position) with a 3D view of the engraver; presses "Show where it will engrave", or a dot of the nine-point picker to visit a corner, an edge or the middle | Draws the engraving's outline on the 3D bed; traces the edge with the laser off, or with the faint dot if asked |
| 6 | **Check** | Reads one summary of every choice, each with a Change link; can save the project; can open Engraver settings | Confirms the engraving fits where the head is; settings changed by hand are marked |
| 7 | **Burn** | Puts goggles on, presses Start; can Pause or Stop | Streams the job, shows progress and time left; adds a real engraving to the saved project's history |

The engraver controls (3D view, position, Home, Set home, arrows, typed position,
step sizes) are one component, `EngraverControls.svelte`, used by both Place and
"See and move the engraver".

### Engraver settings (advanced, on Check, closed by default)

One struct, `choices::Advanced`, where every field left alone means "recommended";
a test proves that nothing changed gives the same instructions as before the
settings existed. All limits are enforced in Rust.

- Speed 100–6000 mm/min and power 1–100 % (recommended: the material table; a
  change of material resets them unless changed by hand, which is marked).
- Passes 1–10 (the time estimate multiplies).
- Line spacing 0.05–0.3 mm, default 0.1. Dots along a sweep stay 0.1 mm apart
  whatever the spacing: finer dots along the way cost no time, every extra sweep does.
- Run-up past each edge: automatic (4 % of speed in mm/s, at least 1 mm) or 0–10 mm.
- Sweep both ways or one way; side to side or front to back (the reach used for
  the bed check follows the sweep direction).
- Swap light and dark; shading method for Photo and Sketch (Floyd–Steinberg by
  default, Stucki, Jarvis, Atkinson, ordered grid, plain threshold).
- Deliberately left out: constant-power mode (M3), greyscale power, air assist,
  Z moves, kerf, perforation, dot mode, ramps, cut-through, other origins,
  cross-hatch, point editing.

### The finished look (Check screen)

Check shows a likeness of the finished engraving, made by `art/burnt.rs` from the
same dots that are engraved. Each sweep leaves a line that fades either side like
a bell curve the width of the laser's spot, so lines further apart than the spot
show pale gaps and closer ones overlap and darken. Darkness follows the energy
put down (power over speed, times passes) compared with the material table's
recommendation, which is taken to give a good dark mark. It is a simple model,
not a measurement: the spot width and the darkness curve are two constants to
tune against real engravings in Stage 4.

**Home** sends the head to the spot chosen with "Set home", or to the middle of
the working area if none was chosen. An engraver that has lost its position
first finds its starting corner, then goes on to that spot.

### Project files (`.photon`)

A ZIP archive written by `src-tauri/src/project.rs` (to a `.part` file, then renamed):

- `manifest.json` — `formatVersion` (1) and app version; name, created, modified;
  the picture's entry and original name; choices (style, width in mm, material,
  laser module, appearance); `advanced` (null = recommended); `resolved` (the
  settings as used when saved, which opening honours, with an offer to "use
  today's recommended settings" if they differ); `result` (size and minutes);
  `history` (each real engraving: when, minutes, finished); `note`. Unknown
  fields are ignored and kept. Lengths are mm, speeds mm/min.
- `images/0.<ext>` — the picture's original bytes, untouched.
- `background.jpg` — the person's own photo of their piece, if any.
- `thumbnail.png` — a small picture of the engraving.

Never saved: serial port, practice mode, machine state, head position, home spot,
step size, goggles ticks, the faint dot choice, or the generated instructions.
A newer `formatVersion`, a damaged file or a missing picture each give a plain
message. Opening restores everything, marks Pick–Material as reached and lands
on Place. `.photon` is registered as Photon Finish's file type.

## Decisions already made

- **Name:** Photon Finish, everywhere — window title, installer, repository.
- **Platforms:** Mac first (for development and testing), Windows for the
  grandparents' laptop. One codebase.
- **Framework:** Tauri 2 — a Rust core with a web-technology interface
  (TypeScript + Svelte). Chosen because the two tracers we want (VTracer,
  Inkvec) are Rust libraries, installers are small, and it is light on an
  old laptop.
- **Distribution:** public GitHub repository; GitHub Actions builds a Mac
  `.dmg` and a Windows installer on every tagged release.
- **Licensing:** LaserGRBL is GPLv3, so it is a reference for behaviour
  only. No code is copied from it. VTracer (MIT/Apache), Inkvec (Apache-2.0)
  and informative-drawings (MIT code) can be used directly with attribution.
- **Job placement:** always "start from where the head is, centred" — the
  LightBurn "Current Position" idea. No coordinates shown to the user.
- **Laser mode:** always variable power (M4), so the beam dims in corners
  and goes off when paused.

## How the code is organised

```
photon-finish/
  src-tauri/            Rust core
    machine/            talking to the engraver
      serial.rs           find the port, open at 115200
      grbl.rs             send lines, count buffer, read "ok"/"error"/status
      simulator.rs        pretend engraver for testing without hardware
      messages.rs         GRBL alarms and errors → plain English
    job/                turning art into machine moves
      raster.rs           scan lines, overscan, bidirectional
      dither.rs           Floyd–Steinberg, Stucki, ordered
      vector.rs           SVG paths → G1/G2/G3 moves
      estimate.rs         time and bounding box
    art/                turning a picture into art
      trace.rs            VTracer and Inkvec
      sketch.rs           informative-drawings model (ONNX)
      text.rs             words → outlines
    materials.rs        Comgo Z1 5W and 10W speed/power tables
    choices.rs          appearance and engraver settings, limits, size rule
    project.rs          .photon project files
  src/                  interface
    lib/work.svelte.ts    the work in hand, shared by every screen
    lib/screens/          one file per screen
  .github/workflows/    Mac and Windows release builds
```

The three Rust parts are deliberately separate: `machine` knows nothing
about pictures, `art` knows nothing about lasers, and `job` joins them.
Each can be tested on its own.

## Build order

Each stage ends with something that can be run and checked.

### Stage 0 — Foundations
- Install Rust on the development Mac (not currently installed; Node, git
  and the GitHub CLI already are).
- Create the Tauri project and the GitHub repository.
- Set up GitHub Actions to produce Mac and Windows builds.
- **Check:** an empty Photon Finish window opens on the Mac, and a Windows
  installer comes out of GitHub.

### Stage 1 — Talk to the machine (and a pretend one)
- Write the simulator first: a fake Grbl 1.1 that answers like the real
  board. The engraver isn't at the development desk, so everything must be
  testable without it.
- Serial connection with auto-detection of the CH340 port.
- GRBL streaming: send lines while tracking the board's 127-byte buffer,
  poll status with `?`, pause `!`, resume `~`, stop (Ctrl-X), jog `$J=`.
- Translate alarms and errors into plain sentences, including the Comgo
  tilt-sensor stop.
- **Check:** automated tests run a full job against the simulator, including
  pause, stop, a mid-job error and an unplugged cable.

### Stage 2 — Photo engraving engine
- Image → greyscale → resize to the chosen size at a fixed line spacing.
- Dithering, scan-line generation with overscan, time estimate.
- On-screen preview drawn from the real G-code, so what you see is what burns.
- **Check:** sample photos produce sensible previews; generated G-code stays
  inside the 400 × 400 mm bed in tests.

### Stage 3 — The five screens, end to end
- Build Pick → Style (Photo only) → Material → Place → Burn against the
  simulator.
- Large buttons, large text, one decision per screen.
- **Check:** a full run-through on the Mac with the simulator, start to finish.

### Stage 4 — First real burn
- Test on the actual Comgo Z1: connection, jogging, outline preview, then a
  small low-power engraving on scrap wood.
- Tune line spacing, overscan and the material table against real results.
- **Check:** a photo engraved on wood that looks right. This is the first
  version worth installing on the grandparents' laptop.
- **Check the faint dot on scrap of the lightest material** (paper or pale
  card, then the palest wood). "Show a faint dot" traces the edge with the laser
  on at 1 % (`job::FAINT_DOT_POWER`, S10) in M4 mode. On the real engraver 3 %
  was plainly visible and judged too bright; 1 % was chosen. Still to confirm: it
  leaves no mark at the 3000 mm/min tracing speed, and adjust the one constant
  if needed; it can never exceed 3 % (`job::FAINT_DOT_LIMIT`), which is enforced
  where the outline is built.
- **Found on the real engraver (first connection):** it greets as `Grbl 1.1f` /
  `COMGO V2.1` and talks at 921600, not the manual's 115200, so the app now tries
  115200, 921600, 230400 and 57600 in turn and keeps the one that answers a
  position query. It does not restart when the port opens. Its settings: `$22=1`
  (homing on), `$23=3`, `$27=1.12`, `$30=1000`, `$32=1` (laser mode),
  `$130=$131=400`.
- **Confirm the bed on the real engraver.** The app now makes the engraver find
  its starting corner before use, works out the bed from where the head rests
  afterwards, and refuses outlines, engravings and arrow moves that would leave
  it. Practice mode only pretends, so check on the Comgo Z1: (1) which corner
  it homes to and that the arrows match (right = +X, back = +Y); (2) that the
  board's `$23` setting really describes the homing direction, since the bed is
  built from it; (3) the true travel — nudge to the far edges and compare with
  `$130`/`$131` (400 mm) less the `$27` pull-off; (4) that a stop mid-engraving
  leaves the corner known, and an alarm asks for it again.

### Stage 5 — Outline style
- Done: edges found in the picture, traced into lines by VTracer's line-art tracer, engraved as line-following moves. Checked on a flat logo, a signature and two photos in practice mode.
- Not done: Inkvec (VTracer alone gave clean logos, so it may not be needed); cut-through option for thin material.
- Unproven until Stage 4: whether the raster speed/power tables give a good line on the real engraver.

### Stage 6 — Sketch style
- Done: the informative-drawings generator is written directly in Rust (no ONNX runtime), matched against PyTorch, and bundled as `src-tauri/resources/sketch.safetensors` ("style 1"). The drawing is engraved with the same dot shading as Photo.
- Licence: code MIT; weights taken from the author's Hugging Face space, which is tagged MIT. The author has not answered a direct question about the weights (GitHub issue 25). Deleting the weights file removes the Sketch style and nothing else.
- Not done: speed on the old Windows laptop is unmeasured (about 2 seconds on an Apple-silicon Mac).
- **Check:** a family photo becomes a recognisable line drawing.

### Stage 7 — Words
- Type text, pick from a few fonts, engrave as outlines or filled.
- **Check:** a name engraves cleanly on a coaster.

### Stage 8 — Polish and release
- Signed installers where practical, automatic update check, a short
  illustrated "first time" guide inside the app.
- README with install steps for a non-technical reader.
- **Check:** installed from GitHub on the Windows laptop by following the
  README only.

### Later
- Changing speed and power while an engraving is running (Grbl's live overrides).
- Row-alignment correction for two-way sweeping: a small per-direction offset,
  tuned on the real engraver, so alternate rows line up at high speed.
- Portrait styles (halftone, stipple, engraving lines) re-written natively
  from the portrait-art methods.
- Saved favourites: "do the last one again".

## Safety built into the design

- Outline preview runs with the laser off unless "Show a faint dot" is ticked.
- The faint dot is off by default and never remembered or saved; it needs its
  own goggles tick on the Place screen each time, which says plainly that the
  laser will be on dimly. Its power is one named constant (1 %), capped at 3 %
  in Rust and not adjustable from the interface. It lights only the edge (the
  trips to and from it are laser-off travel moves), ends with the laser switched
  off, and Stop, Pause, an alarm or a disconnect all leave the laser off.
- An engraving or outline never starts while the head is parked on a corner or
  edge of the picture by the nine-point picker: it is brought back to the middle first.
- Start is only enabled after a "goggles on, staying with the machine" tick.
- Any disconnect, alarm or error stops the job and turns the laser off.
- Jobs that would leave the bed are refused before they start.
- Pause always cuts the beam (a property of M4 mode).

## Open questions

1. **Which Windows version is on the laptop?** Tauri needs Windows 10 or
   newer. Windows 7 or 8 would force a different framework.
2. **Which laser module — 5W or 10W?** It sets the material table and focus
   height. The app can ask on first run, but knowing now helps testing.
3. **When is the engraver available for Stage 4?** Stages 0–3 need no hardware.
