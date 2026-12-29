# Photon Finish

A simple, friendly program for running a **Comgrow Comgo Z1** laser engraver.

Photon Finish is for people who want to engrave a picture without learning laser
software. There are five screens and one decision on each:

1. **Pick** a picture, or a ready-made design saved as an SVG file.
2. **Style** — choose how it should look, by looking.
3. **Material** — say what you are engraving on and how big.
4. **Place** — move the laser over the middle of your piece.
5. **Burn** — goggles on, press Start.

Speed and power come from the tables in the Comgo Z1 manual, so there are no numbers
to type.

## Status

Early. Photo, sketch (pencil drawing), bold black-and-white and outline engraving work end to end against the built-in
practice engraver. **It has not yet been run on a real Comgo Z1.** Do not leave it
unattended with a real machine until that has been done and this note is removed.

## Safety

A laser engraver can start fires and damage eyesight.

- Always wear the safety goggles that came with the engraver.
- Never leave the engraver running on its own.
- Use it in a well-ventilated room.

## Building from source

You need [Node.js](https://nodejs.org) and [Rust](https://rustup.rs).

```sh
npm install
npm run tauri dev      # run it
npm run tauri build    # make an installer
cargo test --manifest-path src-tauri/Cargo.toml
```

On Windows, Photon Finish needs Windows 10 or newer.

## How it is put together

| Folder | What it does |
|---|---|
| `src-tauri/src/machine` | Talks to the engraver over USB, and includes a pretend engraver for practice and testing |
| `src-tauri/src/art` | Turns a picture into burn / don't-burn dots, or into lines (using [VTracer](https://github.com/visioncortex/vtracer)) |
| `src-tauri/src/job` | Turns dots or lines into the moves the engraver makes |
| `src-tauri/src/materials.rs` | Speed and power for each material, from the manual |
| `src` | The five screens |

## Licence

MIT.

The Sketch style uses the line-drawing network from "Learning to generate line
drawings that convey geometry and semantics" by Caroline Chan, Frédo Durand and
Phillip Isola (CVPR 2022). See `src-tauri/resources/README.md` for where its weights
come from. The Outline style uses [VTracer](https://github.com/visioncortex/vtracer).

"Remove the background" uses [U²-Net](https://github.com/xuebinqin/U-2-Net) by Xuebin Qin
and others (Apache-2.0). Its 176 MB weights are not in this repository: run
`scripts/fetch-models.sh` once after cloning to download them.
