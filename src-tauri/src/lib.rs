//! Photon Finish: a simple way to run a Comgrow Comgo Z1 laser engraver.
//!
//! [`machine`] talks to the engraver, [`art`] turns a picture into dots, [`job`] turns
//! dots into moves, and [`materials`] holds the manual's speed and power tables. This
//! file is the thin layer that lets the interface ask for those things.

pub mod art;
pub mod job;
pub mod machine;
pub mod materials;
pub mod placement;

use art::picture::Picture;
use art::Style;
use base64::Engine;
use job::raster::{self, DOT_MM};
use job::Program;
use machine::grbl::Controller;
use machine::simulator::Simulator;
use machine::transport::{self, PortInfo, SerialTransport, Transport};
use machine::{JobKind, MachineState};
use materials::{Material, Module};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

/// The Comgo Z1's working area is 400 mm square (manual, "Parameters").
const BED_MM: f64 = 400.0;
const SMALLEST_MM: f64 = 10.0;
/// In a design that is filled in, anything at least this bright counts as bare paper.
const DESIGN_PAPER: f32 = 0.85;
/// How many times faster than a real engraver practice mode runs.
const PRACTICE_SPEEDUP: f64 = 20.0;
/// Speed of arrow-button moves, mm/min.
const JOG_SPEED: f64 = 3000.0;

#[derive(Default)]
struct App {
    link: Mutex<Option<Controller>>,
    picture: Mutex<Option<Picture>>,
    /// A ready-made design, when that is what was opened instead of a picture.
    design: Mutex<Option<std::sync::Arc<art::design::Design>>>,
    /// The picture in colour at the drawing network's size, for the Sketch style.
    colours: Mutex<Option<image::RgbImage>>,
    /// The loaded picture's background, once it has been found.
    cutout: Mutex<Option<art::cutout::Mask>>,
    /// The subject-finding network, loaded the first time it is needed.
    cutter: std::sync::OnceLock<Option<art::cutout::Network>>,
    /// The pencil drawing of the picture, once it has been made.
    sketch: Mutex<Option<Picture>>,
    /// The drawing network, loaded the first time it is needed.
    sketcher: std::sync::OnceLock<Option<art::sketch::Network>>,
    program: Mutex<Option<Program>>,
    /// Where the head was when the last engraving began, in machine coordinates.
    burn_start: Mutex<Option<(f64, f64)>>,
    /// Where the last arrow press sent the head, and when. Quick presses queue up, so
    /// the next one is measured from here rather than from where the head has got to.
    jog_target: Mutex<Option<((f64, f64), std::time::Instant)>>,
}

type Reply<T> = Result<T, String>;

const NOT_CONNECTED: &str = "The engraver is not connected.";

impl App {
    fn with_link<T>(&self, action: impl FnOnce(&Controller) -> T) -> Reply<T> {
        match self.link.lock().unwrap().as_ref() {
            Some(link) if link.is_connected() || link.snapshot().state == MachineState::Connecting => Ok(action(link)),
            _ => Err(NOT_CONNECTED.into()),
        }
    }
}

fn data_url(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

#[tauri::command]
fn list_ports() -> Vec<PortInfo> {
    transport::list_ports()
}

#[tauri::command]
fn list_materials() -> &'static [Material] {
    materials::MATERIALS
}

/// Open the link to the engraver, or to the pretend one when `practice` is set.
#[tauri::command]
fn connect(app: AppHandle, state: State<App>, port: Option<String>, practice: bool) -> Reply<()> {
    let wire: Box<dyn Transport> = if practice {
        // Locked until it has found its corner, like the real engraver.
        Box::new(Simulator::new(PRACTICE_SPEEDUP, true).0)
    } else {
        let path = port.ok_or("No engraver was found. Check that it is switched on and plugged in.")?;
        Box::new(SerialTransport::open(&path).map_err(|_| {
            "The engraver's connection is in use by another program. \
             Close LaserGRBL or LightBurn if either is open, then try again."
                .to_string()
        })?)
    };
    let mut link = state.link.lock().unwrap();
    // Close any old link first so the port is free.
    *link = None;
    *link = Some(Controller::start(wire, move |event| {
        let _ = app.emit("machine", event);
    }));
    Ok(())
}

#[tauri::command]
fn disconnect(state: State<App>) {
    *state.link.lock().unwrap() = None;
}

/// A picture named when the program was started, as happens when someone drops a file
/// on the Photon Finish icon or picks "Open with".
#[tauri::command]
fn startup_picture() -> Option<String> {
    std::env::args()
        .skip(1)
        .find(|arg| !arg.starts_with('-') && std::path::Path::new(arg).is_file())
}

#[derive(Serialize)]
struct PictureInfo {
    /// Height divided by width.
    aspect: f64,
    /// A ready-made design rather than a photograph.
    design: bool,
    /// A design that can only be engraved by following its lines.
    lines_only: bool,
}

#[tauri::command(async)]
fn load_picture(state: State<App>, path: String) -> Reply<PictureInfo> {
    let path = std::path::Path::new(&path);
    if art::design::is_design(path) {
        let design = art::design::open(path)?;
        let info = PictureInfo {
            aspect: design.aspect(),
            design: true,
            lines_only: design.lines_only(),
        };
        *state.cutout.lock().unwrap() = None;
        *state.design.lock().unwrap() = Some(std::sync::Arc::new(design));
        *state.picture.lock().unwrap() = None;
        *state.colours.lock().unwrap() = None;
        *state.sketch.lock().unwrap() = None;
        *state.program.lock().unwrap() = None;
        return Ok(info);
    }
    let path = path.to_string_lossy().into_owned();
    let image = art::picture::open(std::path::Path::new(&path))?;
    let picture = art::picture::from_image(&image);
    let colours = art::sketch::colours(&image);
    let info = PictureInfo {
        aspect: picture.aspect(),
        design: false,
        lines_only: false,
    };
    *state.cutout.lock().unwrap() = None;
    *state.design.lock().unwrap() = None;
    *state.picture.lock().unwrap() = Some(picture);
    *state.colours.lock().unwrap() = Some(colours);
    *state.sketch.lock().unwrap() = None;
    *state.program.lock().unwrap() = None;
    Ok(info)
}

/// A photograph of the person's own piece, made small enough to sit behind the preview.
#[tauri::command(async)]
fn load_background(path: String) -> Reply<String> {
    const LONGEST_SIDE: u32 = 1400;
    let image = art::picture::open(std::path::Path::new(&path))?;
    let image = image.resize(LONGEST_SIDE, LONGEST_SIDE, image::imageops::FilterType::Triangle);
    let mut jpeg = Vec::new();
    image
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80))
        .map_err(|_| "Photon Finish could not use that picture as a background.".to_string())?;
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&jpeg)
    ))
}

#[derive(Serialize)]
struct Prepared {
    /// The engraving as it will come out, as an image the interface can show.
    preview: String,
    width_mm: f64,
    height_mm: f64,
    minutes: f64,
    /// Widest the picture can be on this engraver, millimetres.
    max_width_mm: f64,
}

/// Where the drawing network's weights are kept.
fn sketch_weights(app: &AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    let path = app
        .path()
        .resolve("resources/sketch.safetensors", tauri::path::BaseDirectory::Resource)
        .ok()?;
    path.is_file().then_some(path)
}

/// Whether this copy of Photon Finish can make pencil drawings.
#[tauri::command]
fn can_sketch(app: AppHandle) -> bool {
    sketch_weights(&app).is_some()
}

/// Where the subject-finding network is kept.
fn cutout_weights(app: &AppHandle) -> Option<std::path::PathBuf> {
    use tauri::Manager;
    let path = app
        .path()
        .resolve("resources/u2net.onnx", tauri::path::BaseDirectory::Resource)
        .ok()?;
    path.is_file().then_some(path)
}

/// Whether this copy of Photon Finish can take the background out of a picture.
#[tauri::command]
fn can_remove_background(app: AppHandle) -> bool {
    cutout_weights(&app).is_some()
}

/// The loaded picture with its background blank, the background found on first use.
fn without_background(app: &AppHandle, state: &App, picture: &Picture) -> Reply<Picture> {
    const UNAVAILABLE: &str = "Removing the background is not available in this copy of Photon Finish.";
    let mut cutout = state.cutout.lock().unwrap();
    if cutout.is_none() {
        let network = state
            .cutter
            .get_or_init(|| art::cutout::Network::from_file(&cutout_weights(app)?).ok())
            .as_ref()
            .ok_or(UNAVAILABLE)?;
        let colours = state.colours.lock().unwrap();
        *cutout = Some(network.background(colours.as_ref().ok_or("Choose a picture first.")?)?);
    }
    Ok(picture.without(cutout.as_ref().expect("found just above")))
}

/// The pencil drawing of the loaded picture, made on first use and then kept.
fn sketch_of_picture(app: &AppHandle, state: &App) -> Reply<Picture> {
    const UNAVAILABLE: &str = "The Sketch style is not available in this copy of Photon Finish.";
    let mut sketch = state.sketch.lock().unwrap();
    if let Some(sketch) = sketch.as_ref() {
        return Ok(sketch.clone());
    }
    let network = state
        .sketcher
        .get_or_init(|| {
            let bytes = std::fs::read(sketch_weights(app)?).ok()?;
            art::sketch::Network::from_safetensors(&bytes).ok()
        })
        .as_ref()
        .ok_or(UNAVAILABLE)?;
    let colours = state.colours.lock().unwrap();
    let drawing = network.sketch(colours.as_ref().ok_or("Choose a picture first.")?);
    *sketch = Some(drawing.clone());
    Ok(drawing)
}

/// Work out the engraving for the loaded picture and remember it as the job to run.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
fn prepare(
    app: AppHandle,
    state: State<App>,
    style: Style,
    width_mm: f64,
    material: String,
    module: Module,
    darkness: f32,
    remove_background: bool,
) -> Reply<Prepared> {
    // A design is drawn fresh at the size asked for; a picture is scaled to it.
    let design = state.design.lock().unwrap().clone();
    if let Some(design) = &design {
        if style == Style::Sketch {
            return Err("Sketch is for photographs.".into());
        }
        if design.lines_only() && style != Style::Outline {
            return Err("This design is made of fine lines, so it can only be engraved as an outline.".into());
        }
    }
    // A sketch stands in for the photograph and is then engraved the same way.
    let picture = if design.is_some() {
        None
    } else if style == Style::Sketch {
        Some(sketch_of_picture(&app, &state)?)
    } else {
        Some(state.picture.lock().unwrap().clone().ok_or("Choose a picture first.")?)
    };
    // The background goes to blank paper before anything else looks at the picture.
    let picture = match picture {
        Some(picture) if remove_background => Some(without_background(&app, &state, &picture)?),
        other => other,
    };
    let aspect = match (&design, &picture) {
        (Some(design), _) => design.aspect(),
        (None, Some(picture)) => picture.aspect(),
        (None, None) => unreachable!("one of the two was loaded above"),
    };
    let at_size = |columns: u32, rows: u32| match (&design, &picture) {
        (Some(design), _) => design.picture(columns, rows),
        (None, Some(picture)) => picture.resized(columns, rows),
        (None, None) => unreachable!("one of the two was loaded above"),
    };
    let material = materials::find(&material).ok_or("Choose a material first.")?;
    let settings = raster::Settings {
        speed_mm_min: material.speed(module),
        power: material.power(module),
    };

    // Leave room on the bed for the run-up at each end of a row, and for tall pictures.
    let widest = (BED_MM - 2.0 * settings.overscan_mm()).min(BED_MM / aspect);
    let width_mm = width_mm.clamp(SMALLEST_MM.min(widest), widest);
    let columns = (width_mm / DOT_MM).round().max(1.0) as u32;
    let rows = ((columns as f64 * aspect).round().max(1.0)) as u32;

    let tone = |mut picture: Picture| {
        picture.auto_levels();
        picture.shift_tone(darkness.clamp(-3.0, 3.0));
        picture
    };
    let (bitmap, program) = if let (Some(design), Style::Outline) = (&design, style) {
        // A design already has its lines; there is nothing to find.
        let drawing = design.drawing(columns as f64 * DOT_MM);
        (drawing.to_bitmap(DOT_MM), job::vector::engrave(&drawing, settings))
    } else if style == Style::Outline {
        let scale = DOT_MM / art::outline::TRACE_MM;
        let coarse = at_size(
            ((columns as f64 * scale).round() as u32).max(1),
            ((rows as f64 * scale).round() as u32).max(1),
        );
        let mut coarse = coarse;
        coarse.auto_levels();
        // For a drawing, "darker" means more lines rather than a darker tone.
        let drawing = art::outline::trace(&coarse, darkness);
        (drawing.to_bitmap(DOT_MM), job::vector::engrave(&drawing, settings))
    } else if let (Some(design), Style::Bold) = (&design, style) {
        // Filled in: every shape burns solid whatever its colour, and only what is
        // white or nearly white is left alone.
        let mut drawn = design.picture(columns, rows);
        let paper = (DESIGN_PAPER + 0.04 * darkness.clamp(-3.0, 3.0)).min(0.99);
        for value in &mut drawn.luma {
            *value = if *value < paper { 0.0 } else { 1.0 };
        }
        let bitmap = art::dither::dots(&drawn, style);
        let program = raster::engrave(&bitmap, settings);
        (bitmap, program)
    } else {
        let bitmap = art::dither::dots(&tone(at_size(columns, rows)), style);
        let program = raster::engrave(&bitmap, settings);
        (bitmap, program)
    };

    let prepared = Prepared {
        preview: data_url(&bitmap.to_png(1400)),
        width_mm: program.width_mm,
        height_mm: program.height_mm,
        minutes: program.seconds / 60.0,
        max_width_mm: widest.floor(),
    };
    *state.program.lock().unwrap() = Some(program);
    Ok(prepared)
}

/// Move the head by a distance in millimetres.
#[tauri::command]
fn jog(state: State<App>, dx: f64, dy: f64) -> Reply<()> {
    state.with_link(|link| {
        // An engraver that cannot find its corner has no known bed to stay on.
        let Some(bed) = link.bed() else {
            link.jog(dx, dy, JOG_SPEED);
            return Ok(());
        };
        let snapshot = link.snapshot();
        let mut target = state.jog_target.lock().unwrap();
        // While earlier presses are still being carried out, carry on from where they
        // end. The state takes a moment to show a move has begun, hence the timer.
        let from = match *target {
            Some((spot, when)) if snapshot.state == MachineState::Jog || when.elapsed().as_millis() < 600 => spot,
            _ => (snapshot.x, snapshot.y),
        };
        let to = placement::clamp(bed, from, dx, dy);
        if (to.0 - from.0).abs() < 0.01 && (to.1 - from.1).abs() < 0.01 {
            return Err("The laser head is already at the edge of the engraver's frame.".to_string());
        }
        link.jog_to(to.0, to.1, JOG_SPEED);
        *target = Some((to, std::time::Instant::now()));
        Ok(())
    })?
}

#[tauri::command]
fn jog_cancel(state: State<App>) -> Reply<()> {
    *state.jog_target.lock().unwrap() = None;
    state.with_link(Controller::jog_cancel)
}

#[tauri::command]
fn home(state: State<App>) -> Reply<()> {
    *state.jog_target.lock().unwrap() = None;
    state.with_link(Controller::home)
}

/// Send the head to a spot given in the engraver's own coordinates, kept on the bed.
#[tauri::command]
fn move_to(state: State<App>, x: f64, y: f64) -> Reply<()> {
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        let (x, y) = match link.bed() {
            Some(bed) => (x.clamp(bed.min_x, bed.max_x), y.clamp(bed.min_y, bed.max_y)),
            None => (x, y),
        };
        link.jog_to(x, y, JOG_SPEED);
    })
}

/// Refuse a job that would carry the head off the bed, or that starts before the
/// engraver knows where the head is. The outline and the engraving share this check,
/// so the outline never passes where the engraving would be refused.
fn check_placement(link: &Controller, program: &Program) -> Reply<()> {
    let snapshot = link.snapshot();
    if snapshot.needs_home {
        return Err("The engraver has to find its starting corner first.".into());
    }
    match link.bed() {
        Some(bed) => placement::fit(bed, (snapshot.x, snapshot.y), program.reach_x_mm, program.height_mm / 2.0),
        None => Ok(()),
    }
}

#[tauri::command]
fn unlock(state: State<App>) -> Reply<()> {
    state.with_link(Controller::unlock)
}

/// Whether this engraver is set up to find its own home corner.
#[tauri::command]
fn can_home(state: State<App>) -> bool {
    state
        .with_link(|link| link.setting(22).is_some_and(|v| v != 0.0))
        .unwrap_or(false)
}

/// Trace the outline of the prepared picture with the laser off.
#[tauri::command]
fn show_outline(state: State<App>) -> Reply<()> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    let lines = job::frame(program.width_mm, program.height_mm);
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        check_placement(link, program)?;
        link.run(JobKind::Frame, lines);
        Ok(())
    })?
}

/// Start engraving the prepared picture.
#[tauri::command]
fn start_burn(state: State<App>) -> Reply<()> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    let lines = program.lines.clone();
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        check_placement(link, program)?;
        let snapshot = link.snapshot();
        *state.burn_start.lock().unwrap() = Some((snapshot.x, snapshot.y));
        link.run(JobKind::Burn, lines);
        Ok(())
    })?
}

/// After an engraving is stopped partway, put the head back over the middle of the
/// piece, where it was when the engraving began, so it can simply be started again.
#[tauri::command]
fn return_to_start(state: State<App>) -> Reply<()> {
    let Some((x, y)) = *state.burn_start.lock().unwrap() else {
        return Ok(());
    };
    state.with_link(|link| link.jog_to(x, y, JOG_SPEED))
}

#[tauri::command]
fn pause(state: State<App>) -> Reply<()> {
    state.with_link(Controller::pause)
}

#[tauri::command]
fn resume(state: State<App>) -> Reply<()> {
    state.with_link(Controller::resume)
}

#[tauri::command]
fn stop(state: State<App>) -> Reply<()> {
    state.with_link(Controller::stop)
}

/// The recent raw conversation with the engraver, for troubleshooting.
#[tauri::command]
fn machine_log(state: State<App>) -> Vec<String> {
    state.with_link(Controller::log).unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            list_ports,
            list_materials,
            connect,
            disconnect,
            startup_picture,
            load_picture,
            load_background,
            move_to,
            can_sketch,
            can_remove_background,
            prepare,
            jog,
            jog_cancel,
            home,
            unlock,
            can_home,
            show_outline,
            start_burn,
            return_to_start,
            pause,
            resume,
            stop,
            machine_log,
        ])
        .run(tauri::generate_context!())
        .expect("Photon Finish could not start");
}

#[cfg(test)]
mod background_tests {
    use super::*;

    #[test]
    fn a_photo_of_the_piece_is_made_small_enough_to_show() {
        let path = std::env::temp_dir().join("photon-finish-background-test.png");
        image::RgbImage::from_pixel(3000, 1000, image::Rgb([180, 140, 90]))
            .save(&path)
            .unwrap();
        let shown = load_background(path.to_string_lossy().into_owned()).unwrap();
        let _ = std::fs::remove_file(&path);
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(shown.strip_prefix("data:image/jpeg;base64,").expect("a JPEG the screen can show"))
            .unwrap();
        let image = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((image.width(), image.height()), (1400, 467));
    }

    #[test]
    fn something_that_is_not_a_picture_is_refused_politely() {
        let message = load_background("/no/such/file.jpg".into()).unwrap_err();
        assert!(message.contains("could not open that picture"), "{message}");
    }
}
