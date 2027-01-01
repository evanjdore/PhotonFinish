<p align="center"><img src="docs/images/logo-readme.png" alt="PhotonFinish" width="480"></p>

# PhotonFinish

A simple, friendly program for engraving pictures with a **Comgrow Comgo Z1** laser engraver. Engravers that use the Grbl control language are likely to work, but have not been tested yet (for example the Creality Falcon, Ortur Laser Master, Atomstack A5 and Sculpfun S9).

My grandmother got this laser engraver last year, but the available programs were too complicated for her to use it. I made this program so that it makes the process simpler and with a nicer GUI.

PhotonFinish is for people who want to engrave a photo or a logo without learning laser software. It asks one plain question at a time, shows you what the result will look like, and takes the laser's speed and power from the Comgo Z1 manual so there are no numbers to know. It runs on Mac and on Windows 10 or 11.

> **Status: early.** PhotonFinish has connected to, moved and engraved wood with one real Comgo Z1, from a Mac. It also installs and runs on Windows. The settings for the other materials have not been tried on a real piece. Try a scrap piece first, and never leave the engraver running unattended.

![The Style step, showing a photo of a pigeon as four previews on wood: Photo, Sketch, Bold and Outline](docs/images/style.jpg)

![The Place step, showing a 3D drawing of the engraver with an orange patch on its bed where the picture will go, beside the buttons for moving the laser](docs/images/place.jpg)

## What it does

- **Photos and pictures** (JPG, PNG, BMP, GIF, WebP) in four styles: Photo, Sketch (a pencil drawing), Bold and Outline.
- **Ready-made designs** saved as SVG files, such as logos and lettering, engraved exactly as drawn. Silhouette Studio (`.studio3`) files open too, as outlines.
- **Fine-tuning by eye**: lighter or darker, contrast, how many lines, and removing the background behind the main subject.
- **Size typed in cm or inches**, always in the picture's own proportions. With the background removed, the size is that of the subject alone.
- **Finds the engraver by itself.** Plug it in and switch it on; there is no connection speed or port to choose.
- **Ten materials**, from wood and leather to glass and stainless steel, for the 5 watt and 10 watt lasers.
- **Reads the working area from the engraver**, and lets you correct it if the engraver reports it wrongly.
- **A 3D view of the engraver** that shows where the picture will go, and traces its edge before you start, with the laser off or as a faint dot.
- **Lining up your piece**: say whether it is a rectangle, circle or oval and how big, and the previews show the picture on it, the 3D view shows it on the bed, and the laser head can trace its edge.
- **A test card for each material**: a grid of squares at different powers and speeds, plus lettering, line and shading samples. Pick the square that came out best and it becomes that material's setting.
- **A preview of the finished look** worked out from the settings in use.
- **Saved projects** (`.photon` files) that keep a picture and all its choices for next time.
- **Practice mode**, to try everything with no engraver plugged in.
- **Engraver settings** (speed, power, number of passes and more) for people who want to change them by hand. Nobody has to.

## Other engravers

PhotonFinish was built for, and has only been tested on, the Comgrow Comgo Z1. It is **likely to work with other engravers that use the same control language, Grbl**, which most open-frame diode laser engravers do (anything that works with LaserGRBL is a candidate). **None of them has been tested.**

Likely to work, but untested. These are about the same size as the Comgo Z1:

| Maker | Models |
|---|---|
| Creality | CR-Laser Falcon 5W and 10W, Falcon2 |
| Ortur | Laser Master 2, Laser Master 2 Pro, Laser Master 3 |
| Atomstack | A5, A10, X7 and their Pro versions |
| Sculpfun | S6, S9, S10, S30 |
| Longer | Ray5 |
| TwoTrees | TTS-55, TTS-10 |

Smaller engravers, such as the Ortur Aufero Laser 1 and 2, NEJE Master 2 and 2S, TwoTrees TT-5.5S and other 300 × 300 mm frames: check that the working area PhotonFinish shows matches the engraver before moving the laser head.

Less certain: the xTool D1 and D1 Pro, which accept Grbl-style instructions but have quirks of their own.

This list comes from which engravers are known to use Grbl, not from trying them, and makers sometimes change the electronics between versions of a model. A quick test: if an engraver works with LaserGRBL, it uses Grbl.

If you try it on another engraver, keep in mind what it currently assumes:

- the working area the engraver itself reports (Grbl settings `$130` and `$131`). Many engravers report it wrongly from the factory, so check the "Working area" line on the Place step and press **Change** to type the real size if it is off;
- that the engraver's full power is the value 1000 (Grbl setting `$30=1000`);
- speed and power for each material taken from the Comgo Z1 manual for its 5 watt and 10 watt lasers. Test on a scrap piece and adjust in Engraver settings.

It will not work with engravers that do not use Grbl, such as CO2 lasers with Ruida controllers or machines that only work through their maker's own app.

## The user guide

The guide walks through a whole engraving with a screenshot of every step. Read it at **[evanjdore.github.io/PhotonFinish](https://evanjdore.github.io/PhotonFinish/)**. Its pages are kept in [`docs/`](docs/) and published with GitHub Pages.

## Installing

Download one file from the [newest release](https://github.com/evanjdore/PhotonFinish/releases/latest), under **Assets**.

### Mac

1. Download the file ending in `.dmg`. One file works on both Apple silicon and Intel Macs.
2. Open it, and drag **PhotonFinish** onto the **Applications** folder in the window that appears.
3. Open **Applications** (or Launchpad) and open PhotonFinish. The first time, the Mac refuses and says it cannot check the app. Close that warning.
4. Open **System Settings → Privacy & Security**, scroll down to the line about PhotonFinish and press **Open Anyway**. This is needed once; after that it opens like any other app and stays in Applications.

### Windows 10 or 11

1. Download the file ending in `-setup.exe`.
2. Open it. If a blue "Windows protected your PC" box appears, press **More info**, then **Run anyway**.
3. Press **Next**, **Install**, then **Finish**. No administrator password is needed.
4. Open PhotonFinish from the new **icon on the desktop**, or from the Start menu.

The installers are not signed, which is why both systems warn you the first time. On Windows the engraver may also need a USB driver before the computer can see it; Windows usually fetches it by itself. This has not been checked yet.

The guide's [Install page](https://evanjdore.github.io/PhotonFinish/install.html) has the full steps.

## How it works

Seven steps, with Back and Next at the bottom. Any step you have reached can be opened again from the bar at the top, and nothing you chose is lost.

1. **Pick** a photo, a design, or a saved project.
2. **Style**: choose how it should look, by looking.
3. **Appearance**: fine-tune the look and set the size.
4. **Material**: say what you are engraving on and which laser is fitted.
5. **Place**: move the laser over your piece and see where the picture will go.
6. **Check**: read everything back, and save the project if you like.
7. **Burn**: goggles on, press Start. Pause or Stop at any time.

See [Your first engraving](https://evanjdore.github.io/PhotonFinish/walkthrough.html) in the guide.

## Safety

A laser engraver can start fires and damage eyesight.

- Always wear the safety goggles that came with the engraver.
- Never leave the engraver running on its own.
- Use it in a well-ventilated room.

PhotonFinish helps where it can: Start stays switched off until you confirm your goggles are on, the edge of the picture is traced with the laser off unless you ask for the faint dot, an engraving that would leave the working area is refused, and any alarm, error or lost connection stops the engraving with the laser off.

## Building from source

You need [Node.js](https://nodejs.org) and [Rust](https://rustup.rs).

```sh
npm install
bash scripts/fetch-models.sh   # once: downloads the background remover (176 MB)
npm run tauri dev              # run it
npm run tauri build            # make an installer
cargo test --manifest-path src-tauri/Cargo.toml
```

Pushing a tag that starts with `v` builds the Mac `.dmg` and the Windows installer and attaches them to a draft release (see `.github/workflows/release.yml`). Publish the draft on GitHub to make it the newest release. The Windows installer puts an icon on the desktop and in the Start menu (`src-tauri/windows/hooks.nsh`).

| Folder | What it does |
|---|---|
| `src` | The seven screens (Svelte) |
| `src-tauri/src/machine` | Talks to the engraver over USB, and includes the practice engraver |
| `src-tauri/src/art` | Turns a picture into dots or lines, and works out the finished look |
| `src-tauri/src/job` | Turns dots or lines into the moves the engraver makes |
| `src-tauri/src/materials.rs` | Speed and power for each material, from the manual |
| `src-tauri/src/choices.rs` | Appearance and engraver settings, and their limits |
| `src-tauri/src/project.rs` | Saved `.photon` projects |
| `docs` | The user guide |

[BUILD_PLAN.md](BUILD_PLAN.md) records how the app is designed and what is still to do.

## Credits

- **Sketch style:** the line-drawing network from "Learning to generate line drawings that convey geometry and semantics" by Caroline Chan, Frédo Durand and Phillip Isola (CVPR 2022). The code is MIT licensed. The author has not yet confirmed the license of the weights themselves; see [`src-tauri/resources/README.md`](src-tauri/resources/README.md).
- **Remove the background:** [U²-Net](https://github.com/xuebinqin/U-2-Net) by Xuebin Qin and others (Apache-2.0). Its weights are downloaded by `scripts/fetch-models.sh` and are not in this repository.
- **Outline style:** [VTracer](https://github.com/visioncortex/vtracer).
- **Material photographs:** from Unsplash, listed in [`static/textures/CREDITS.md`](static/textures/CREDITS.md). The source of `steel.jpg` is not recorded and must be confirmed before this repository is made public.
- Built with [Tauri](https://tauri.app) and [Svelte](https://svelte.dev).

## License

[MIT](LICENSE).
