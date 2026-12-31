//! PhotonFinish: a simple way to run a Comgrow Comgo Z1 laser engraver.
//!
//! [`machine`] talks to the engraver, [`art`] turns a picture into dots, [`job`] turns
//! dots into moves, and [`materials`] holds the manual's speed and power tables. This
//! file is the thin layer that lets the interface ask for those things.

pub mod art;
pub mod awake;
pub mod choices;
pub mod job;
pub mod machine;
pub mod materials;
pub mod placement;
pub mod project;
pub mod testcard;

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
use choices::{Advanced, Appearance, Limits, Resolved};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// The Comgo Z1's working area is 400 mm square (manual, "Parameters").
const BED_MM: f64 = 400.0;
/// In a design that is filled in, anything at least this bright counts as bare paper.
const DESIGN_PAPER: f32 = 0.85;
/// How many times faster than a real engraver practice mode runs.
const PRACTICE_SPEEDUP: f64 = 20.0;
/// Speed of arrow-button moves, mm/min.
const JOG_SPEED: f64 = 3000.0;

#[derive(Default)]
struct App {
    link: Mutex<Option<Controller>>,
    /// Held while an engraving runs, so the computer does not go to sleep partway.
    awake: Mutex<Option<awake::Awake>>,
    picture: Mutex<Option<Picture>>,
    /// A ready-made design, when that is what was opened instead of a picture.
    design: Mutex<Option<std::sync::Arc<art::design::Design>>>,
    /// The picture in colour at the drawing network's size, for the Sketch style.
    colours: Mutex<Option<image::RgbImage>>,
    /// The loaded picture's background, once it has been found.
    cutout: Mutex<Option<art::cutout::Mask>>,
    /// Height divided by width of the picture as last worked out, when taking its
    /// background out trimmed it to its subject. Sizes typed in follow this shape.
    trimmed_aspect: Mutex<Option<f64>>,
    /// The subject-finding network, loaded the first time it is needed.
    cutter: std::sync::OnceLock<Option<art::cutout::Network>>,
    /// The picture as it was opened, for drawing it again at another level of detail.
    image: Mutex<Option<std::sync::Arc<image::DynamicImage>>>,
    /// The picture's file exactly as it was opened, for saving in a project.
    source: Mutex<Option<Source>>,
    /// The person's own photo of their piece, as a JPEG, when they have given one.
    backdrop: Mutex<Option<Vec<u8>>>,
    /// The pencil drawing of the picture once made, with the level of detail it has.
    sketch: Mutex<Option<(i32, Picture)>>,
    /// What the last `prepare` came to, for saving in a project.
    ready: Mutex<Option<Ready>>,
    /// The saved project being worked on, if there is one.
    project: Mutex<Option<OpenProject>>,
    /// Set while the head is parked on a corner or edge of the picture to check it.
    parked: Mutex<Option<Parked>>,
    /// Files the person asked to open from outside the program, oldest first.
    asked_to_open: Mutex<Vec<String>>,
    /// The drawing network, loaded the first time it is needed.
    sketcher: std::sync::OnceLock<Option<art::sketch::Network>>,
    program: Mutex<Option<Program>>,
    /// Where the head was when the last engraving began, in machine coordinates.
    burn_start: Mutex<Option<(f64, f64)>>,
    /// Where the last arrow press sent the head, and when. Quick presses queue up, so
    /// the next one is measured from here rather than from where the head has got to.
    jog_target: Mutex<Option<((f64, f64), std::time::Instant)>>,
    /// Set while the faint dot is being kept on with the head still: which lighting
    /// this is, so that an old timer cannot put out a newer one.
    dot: Mutex<Option<u64>>,
}

/// How long the faint dot may stay on with the head still before it puts itself out.
const DOT_TIME: std::time::Duration = std::time::Duration::from_secs(120);

/// A picture's own file: what it was called and every byte of it.
struct Source {
    name: String,
    bytes: Vec<u8>,
}

/// The head sent to a point on the picture's edge: where the picture's middle is, and
/// where the head was sent, both in the engraver's own coordinates.
#[derive(Clone, Copy)]
struct Parked {
    centre: (f64, f64),
    at: (f64, f64),
    when: std::time::Instant,
}

impl App {
    /// Where the middle of the picture is: where the head is, unless it is parked on
    /// the picture's edge, in which case where it was before it went there. Moving the
    /// head any other way ends the parking, and the middle is the head once more.
    fn centre(&self, snapshot: &machine::Snapshot) -> (f64, f64) {
        match *self.parked.lock().unwrap() {
            Some(parked)
                if (snapshot.x - parked.at.0).hypot(snapshot.y - parked.at.1) < 0.05
                    || snapshot.state == MachineState::Jog
                    || parked.when.elapsed().as_millis() < 600 =>
            {
                parked.centre
            }
            _ => (snapshot.x, snapshot.y),
        }
    }

    /// Put out the faint dot if it is being kept on.
    fn dot_off(&self) {
        if self.dot.lock().unwrap().take().is_some() {
            let _ = self.with_link(|link| link.standing_dot(None));
        }
    }

    /// Refuse to start from a corner: everything is centred on where the head starts.
    fn at_the_middle(&self, snapshot: &machine::Snapshot) -> Reply<()> {
        let centre = self.centre(snapshot);
        if (snapshot.x - centre.0).hypot(snapshot.y - centre.1) < 0.05 {
            Ok(())
        } else {
            Err("The laser head is at the edge of the picture. Press the middle dot to bring it back first.".into())
        }
    }
}

struct Ready {
    resolved: Resolved,
    outcome: project::Outcome,
    thumbnail: Vec<u8>,
    /// What is needed to picture the finished engraving.
    burn: art::burnt::Burn,
}

struct OpenProject {
    path: std::path::PathBuf,
    created: String,
    history: Vec<project::Burned>,
    other: serde_json::Map<String, serde_json::Value>,
}

type Reply<T> = Result<T, String>;

const NOT_CONNECTED: &str = "The engraver is not connected.";

impl App {
    /// How far the head can travel (across, front to back): what the connected
    /// engraver reports or someone typed, else the Comgo Z1's.
    fn bed_mm(&self) -> (f64, f64) {
        self.link
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|link| link.area())
            .map_or((BED_MM, BED_MM), |area| (area.width_mm, area.depth_mm))
    }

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
    *state.awake.lock().unwrap() = None;
    *link = Some(Controller::start(wire, move |event| {
        // The engraving is over, however it ended: the computer may sleep again.
        if matches!(
            event,
            machine::Event::JobFinished { kind: JobKind::Burn }
                | machine::Event::JobStopped { kind: JobKind::Burn }
                | machine::Event::JobFailed { kind: JobKind::Burn, .. }
                | machine::Event::Disconnected { .. }
        ) {
            *app.state::<App>().awake.lock().unwrap() = None;
        }
        let _ = app.emit("machine", event);
    }));
    Ok(())
}

#[tauri::command]
fn disconnect(state: State<App>) {
    state.dot_off();
    *state.link.lock().unwrap() = None;
    *state.awake.lock().unwrap() = None;
}

/// A picture named when the program was started, as happens when someone drops a file
/// on the PhotonFinish icon or picks "Open with".
#[tauri::command]
fn startup_picture(state: State<App>) -> Option<String> {
    // macOS hands over a double-clicked file as an event; Windows names it on the
    // command line.
    let mut asked = state.asked_to_open.lock().unwrap();
    if !asked.is_empty() {
        return Some(asked.remove(0));
    }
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
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let info = load(&state, path, name)?;
    // A picture opened on its own starts a fresh piece of work.
    *state.project.lock().unwrap() = None;
    Ok(info)
}

/// Make the picture or design at `path` the one being worked on. `name` is what its
/// file is called as far as the person is concerned.
fn load(state: &App, path: &std::path::Path, name: String) -> Reply<PictureInfo> {
    let bytes = std::fs::read(path).map_err(|_| "PhotonFinish could not open that file.".to_string())?;
    let (info, design, picture, colours, image) = if art::design::is_design(path) {
        let design = art::design::open(path)?;
        let info = PictureInfo {
            aspect: design.aspect(),
            design: true,
            lines_only: design.lines_only(),
        };
        (info, Some(std::sync::Arc::new(design)), None, None, None)
    } else {
        let image = art::picture::open(path)?;
        let picture = art::picture::from_image(&image);
        let colours = art::sketch::colours(&image);
        let info = PictureInfo {
            aspect: picture.aspect(),
            design: false,
            lines_only: false,
        };
        (info, None, Some(picture), Some(colours), Some(std::sync::Arc::new(image)))
    };
    *state.cutout.lock().unwrap() = None;
    *state.trimmed_aspect.lock().unwrap() = None;
    *state.design.lock().unwrap() = design;
    *state.picture.lock().unwrap() = picture;
    *state.colours.lock().unwrap() = colours;
    *state.image.lock().unwrap() = image;
    *state.source.lock().unwrap() = Some(Source { name, bytes });
    *state.sketch.lock().unwrap() = None;
    *state.program.lock().unwrap() = None;
    *state.ready.lock().unwrap() = None;
    Ok(info)
}

/// A photograph of the person's own piece, made small enough to sit behind the preview.
#[tauri::command(async)]
fn load_background(state: State<App>, path: String) -> Reply<String> {
    let jpeg = background_jpeg(&path)?;
    let shown = jpeg_url(&jpeg);
    *state.backdrop.lock().unwrap() = Some(jpeg);
    Ok(shown)
}

fn background_jpeg(path: &str) -> Reply<Vec<u8>> {
    const LONGEST_SIDE: u32 = 1400;
    let image = art::picture::open(std::path::Path::new(path))?;
    let image = image.resize(LONGEST_SIDE, LONGEST_SIDE, image::imageops::FilterType::Triangle);
    let mut jpeg = Vec::new();
    image
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80))
        .map_err(|_| "PhotonFinish could not use that picture as a background.".to_string())?;
    Ok(jpeg)
}

/// Go back to the material's own look behind the preview.
#[tauri::command]
fn forget_background(state: State<App>) {
    *state.backdrop.lock().unwrap() = None;
}

fn jpeg_url(jpeg: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    )
}

#[derive(Serialize)]
struct Prepared {
    /// The engraving as it will come out, as an image the interface can show.
    preview: String,
    width_mm: f64,
    height_mm: f64,
    minutes: f64,
    /// Widest and narrowest the picture can be on this engraver, millimetres.
    max_width_mm: f64,
    min_width_mm: f64,
    /// The engraver settings used, after anything changed by hand.
    resolved: Resolved,
    /// The run-up past each end of a sweep that those settings come to, millimetres.
    run_up_mm: f64,
    /// What PhotonFinish recommends for this material.
    recommended_speed_mm_min: f64,
    recommended_power_percent: f64,
}

/// Everything chosen about an engraving.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Job {
    style: Style,
    width_mm: f64,
    material: String,
    module: Module,
    #[serde(default)]
    appearance: Appearance,
    #[serde(default)]
    advanced: Advanced,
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

/// Whether this copy of PhotonFinish can make pencil drawings.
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

/// Whether this copy of PhotonFinish can take the background out of a picture.
#[tauri::command]
fn can_remove_background(app: AppHandle) -> bool {
    cutout_weights(&app).is_some()
}

/// The loaded picture with its background blank, the background found on first use.
fn without_background(app: &AppHandle, state: &App, picture: &Picture) -> Reply<Picture> {
    const UNAVAILABLE: &str = "Removing the background is not available in this copy of PhotonFinish.";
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
    let cutout = cutout.as_ref().expect("found just above");
    // Only the subject is engraved, so only the subject is measured and outlined.
    let kept = picture.without(cutout);
    Ok(match cutout.subject_box() {
        Some(found) => kept.trimmed(found),
        None => kept,
    })
}

/// The pencil drawing of the loaded picture at one level of detail. Drawing takes a
/// few seconds, so the last one is kept; asking for another level of detail draws it
/// again, and nothing else (the background that was found stays good).
fn sketch_of_picture(app: &AppHandle, state: &App, appearance: &Appearance) -> Reply<Picture> {
    const UNAVAILABLE: &str = "The Sketch style is not available in this copy of PhotonFinish.";
    let mut sketch = state.sketch.lock().unwrap();
    if let Some((_, sketch)) = sketch.as_ref().filter(|(detail, _)| *detail == appearance.sketch_detail) {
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
    let image = state.image.lock().unwrap().clone().ok_or("Choose a picture first.")?;
    let drawing = network.sketch(&art::sketch::colours_at(&image, appearance.sketch_side()));
    *sketch = Some((appearance.sketch_detail, drawing.clone()));
    Ok(drawing)
}

/// A grid of dots that are not square, redrawn on a square grid so it looks right as a
/// picture: `pitch` is the size of one dot, (across, down).
fn squared(bitmap: &art::Bitmap, pitch: (f64, f64)) -> art::Bitmap {
    if (pitch.0 - pitch.1).abs() < 1e-9 {
        return bitmap.clone();
    }
    let finest = pitch.0.min(pitch.1);
    let width = ((bitmap.width as f64 * pitch.0 / finest).round() as usize).max(1);
    let height = ((bitmap.height as f64 * pitch.1 / finest).round() as usize).max(1);
    let mut burn = Vec::with_capacity(width * height);
    for y in 0..height {
        let row = (y * bitmap.height / height).min(bitmap.height - 1);
        for x in 0..width {
            burn.push(bitmap.burn[row * bitmap.width + (x * bitmap.width / width).min(bitmap.width - 1)]);
        }
    }
    art::Bitmap { width, height, burn }
}

/// Work out the engraving for the loaded picture and remember it as the job to run.
#[tauri::command(async)]
fn prepare(app: AppHandle, state: State<App>, job: Job) -> Reply<Prepared> {
    let Job { style, width_mm, material, module, appearance, advanced } = job;
    let appearance = appearance.clamped();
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
    let original = state.picture.lock().unwrap().clone();
    // A sketch stands in for the photograph and is then engraved the same way.
    let picture = if design.is_some() {
        None
    } else if style == Style::Sketch {
        Some(sketch_of_picture(&app, &state, &appearance)?)
    } else {
        Some(original.clone().ok_or("Choose a picture first.")?)
    };
    // The background goes to blank paper before anything else looks at the picture.
    let picture = match picture {
        Some(picture) if appearance.remove_background => Some(without_background(&app, &state, &picture)?),
        other => other,
    };
    // The size follows the picture as it was opened, whatever the style, unless taking
    // the background out left only its subject.
    let trimmed = picture.as_ref().filter(|_| appearance.remove_background).map(|picture| picture.aspect());
    *state.trimmed_aspect.lock().unwrap() = trimmed;
    let aspect = match (&design, trimmed, &original) {
        (Some(design), _, _) => design.aspect(),
        (None, Some(trimmed), _) => trimmed,
        (None, None, Some(picture)) => picture.aspect(),
        (None, None, None) => return Err("Choose a picture first.".into()),
    };
    let at_size = |columns: u32, rows: u32| match (&design, &picture) {
        (Some(design), _) => design.picture(columns, rows),
        (None, Some(picture)) => picture.resized(columns, rows),
        (None, None) => unreachable!("one of the two was loaded above"),
    };
    let material = materials::find(&material).ok_or("Choose a material first.")?;
    let (usual_speed, usual_power) = (material.speed(module), material.power(module) / 10.0);
    let resolved = advanced.resolve(usual_speed, usual_power);
    let settings = resolved.raster();

    // Leave room on the bed for the run-up at each end of a sweep, and for tall pictures.
    let limits = Limits::on_bed(state.bed_mm(), aspect, &settings);
    let width_mm = if width_mm.is_finite() { width_mm } else { limits.smallest_mm };
    let width_mm = width_mm.clamp(limits.smallest_mm, limits.widest_mm);
    let columns = (width_mm / DOT_MM).round().max(1.0) as u32;
    let rows = ((columns as f64 * aspect).round().max(1.0)) as u32;

    let mut swept: Option<art::Bitmap> = None;
    let (bitmap, program) = if let (Some(design), Style::Outline) = (&design, style) {
        // A design already has its lines; there is nothing to find.
        let drawing = design.drawing(columns as f64 * DOT_MM);
        (drawing.to_bitmap(DOT_MM), job::vector::engrave(&drawing, settings))
    } else if style == Style::Outline {
        let scale = DOT_MM / art::outline::TRACE_MM;
        let mut coarse = at_size(
            ((columns as f64 * scale).round() as u32).max(1),
            ((rows as f64 * scale).round() as u32).max(1),
        );
        coarse.auto_levels();
        let drawing = art::outline::trace_keeping(&coarse, appearance.lines, appearance.speck_mm);
        (drawing.to_bitmap(DOT_MM), job::vector::engrave(&drawing, settings))
    } else {
        // The grid follows the line spacing across the sweeps.
        let (columns, rows) = settings.grid(columns, rows);
        let toned = if let (Some(design), Style::Bold) = (&design, style) {
            // Filled in: every shape burns solid whatever its colour, and only what is
            // white or nearly white is left alone.
            let mut drawn = design.picture(columns, rows);
            let paper = (DESIGN_PAPER + 0.04 * appearance.cutoff).min(0.99);
            for value in &mut drawn.luma {
                *value = if *value < paper { 0.0 } else { 1.0 };
            }
            drawn
        } else {
            let mut toned = at_size(columns, rows);
            toned.auto_levels();
            match style {
                // Moving the tones moves what falls either side of the cut-off.
                Style::Bold => toned.shift_tone(appearance.cutoff),
                Style::Photo => {
                    toned.shift_tone(appearance.darkness);
                    toned.shift_contrast(appearance.contrast);
                }
                _ => toned.shift_tone(appearance.darkness),
            }
            toned
        };
        let mut bitmap = art::dither::dots(&toned, style, resolved.shading);
        if resolved.invert {
            for dot in &mut bitmap.burn {
                *dot = !*dot;
            }
        }
        let program = raster::engrave(&bitmap, settings);
        let shown = squared(&bitmap, settings.pitch());
        swept = Some(bitmap);
        (shown, program)
    };
    let program = program.repeated(resolved.passes);

    let outcome = project::Outcome {
        width_mm: program.width_mm,
        height_mm: program.height_mm,
        minutes: program.seconds / 60.0,
    };
    let prepared = Prepared {
        preview: data_url(&bitmap.to_png(1400)),
        width_mm: program.width_mm,
        height_mm: program.height_mm,
        minutes: outcome.minutes,
        max_width_mm: limits.widest_mm,
        min_width_mm: limits.smallest_mm,
        resolved,
        run_up_mm: settings.overscan_mm(),
        recommended_speed_mm_min: usual_speed,
        recommended_power_percent: usual_power,
    };
    *state.ready.lock().unwrap() = Some(Ready {
        resolved,
        outcome,
        thumbnail: bitmap.to_png(256),
        burn: art::burnt::Burn {
            strength: art::burnt::strength(settings.speed_mm_min, settings.power, resolved.passes, usual_speed, usual_power * 10.0),
            drawn: swept.is_none(),
            pitch: if swept.is_some() { settings.pitch() } else { (DOT_MM, DOT_MM) },
            up_and_down: settings.sweep == raster::Sweep::UpAndDown,
            dots: swept.unwrap_or(bitmap),
        },
    });
    *state.program.lock().unwrap() = Some(program);
    Ok(prepared)
}

#[derive(Serialize)]
struct TestCard {
    prepared: Prepared,
    /// The power and speed squares, for choosing the one that came out best.
    squares: Vec<testcard::Square>,
}

/// Make a test card for a material and remember it as the job to run. It is always
/// made from the settings PhotonFinish recommends, whatever has been changed by hand.
#[tauri::command(async)]
fn prepare_test_card(state: State<App>, kind: testcard::Kind, material: String, module: Module, date: String) -> Reply<TestCard> {
    let material = materials::find(&material).ok_or("Choose a material first.")?;
    let (usual_speed, usual_power) = (material.speed(module), material.power(module) / 10.0);
    let laser = match module {
        Module::FiveWatt => "5 watt laser",
        Module::TenWatt => "10 watt laser",
    };
    // Only a date is engraved: keep whatever is passed short and plain.
    let date: String = date.chars().filter(|c| c.is_alphanumeric() || " ,./-".contains(*c)).take(24).collect();
    let card = testcard::make(kind, &format!("{} · {laser}", material.name), &date, usual_speed, usual_power)?;
    let program = card.program;
    let bed = state.bed_mm();
    if 2.0 * program.reach_x_mm > bed.0 || 2.0 * program.reach_y_mm > bed.1 {
        return Err(match kind {
            testcard::Kind::Full => "The full test card is too big for this engraver. Choose the small card.".into(),
            testcard::Kind::Small => "The test card is too big for this engraver.".into(),
        });
    }
    let prepared = Prepared {
        preview: data_url(&card.preview),
        width_mm: program.width_mm,
        height_mm: program.height_mm,
        minutes: program.seconds / 60.0,
        max_width_mm: program.width_mm,
        min_width_mm: program.width_mm,
        resolved: Advanced::default().resolve(usual_speed, usual_power),
        run_up_mm: card.run_up_mm,
        recommended_speed_mm_min: usual_speed,
        recommended_power_percent: usual_power,
    };
    // A test card has no picture to save or to picture finished.
    *state.ready.lock().unwrap() = None;
    *state.program.lock().unwrap() = Some(program);
    Ok(TestCard { prepared, squares: card.squares })
}

/// A likeness of the finished engraving for the last `prepare`: how dark it should come
/// out with the speed, power, passes and line spacing in use.
#[tauri::command(async)]
fn finished_look(state: State<App>) -> Reply<String> {
    let burn = state.ready.lock().unwrap().as_ref().map(|ready| ready.burn.clone()).ok_or("Choose a picture first.")?;
    Ok(data_url(&art::burnt::picture(&burn, 1400)))
}

/// The size that goes with a width or height someone typed, keeping the picture's own
/// proportions and what fits on the engraver.
#[tauri::command]
fn size_from(state: State<App>, side: choices::Side, typed_mm: f64, material: String, module: Module, advanced: Option<Advanced>) -> Reply<choices::Sized> {
    let trimmed = *state.trimmed_aspect.lock().unwrap();
    let aspect = match (state.design.lock().unwrap().as_ref(), trimmed, state.picture.lock().unwrap().as_ref()) {
        (Some(design), _, _) => design.aspect(),
        (None, Some(trimmed), _) => trimmed,
        (None, None, Some(picture)) => picture.aspect(),
        (None, None, None) => return Err("Choose a picture first.".into()),
    };
    // Before a material is chosen, allow for the longest run-up any material needs.
    let settings = match materials::find(&material) {
        Some(material) => advanced.unwrap_or_default().resolve(material.speed(module), material.power(module) / 10.0).raster(),
        None => raster::Settings::recommended(6000.0, 0.0),
    };
    if !typed_mm.is_finite() {
        return Err("That is not a size.".into());
    }
    Ok(choices::size_from(side, typed_mm, aspect, Limits::on_bed(state.bed_mm(), aspect, &settings)))
}

/// Use a typed working area in place of what the engraver reports, or go back to what
/// it reports when no size is given.
#[tauri::command]
fn set_working_area(state: State<App>, width_mm: Option<f64>, depth_mm: Option<f64>) -> Reply<()> {
    let typed = match (width_mm, depth_mm) {
        (Some(width), Some(depth)) => {
            let range = machine::Area::TYPED_RANGE;
            if !(range.contains(&width) && range.contains(&depth)) {
                return Err("That is not a size an engraver can be. Type each side in full, between 5 cm and 2 meters.".into());
            }
            Some((width, depth))
        }
        _ => None,
    };
    *state.jog_target.lock().unwrap() = None;
    *state.parked.lock().unwrap() = None;
    state.with_link(|link| link.set_travel(typed))
}

/// Move the head by a distance in millimetres.
#[tauri::command]
fn jog(state: State<App>, dx: f64, dy: f64) -> Reply<()> {
    state.with_link(|link| {
        // Arrows move the picture's middle along with the head, parked or not.
        *state.parked.lock().unwrap() = None;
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
    state.dot_off();
    *state.jog_target.lock().unwrap() = None;
    *state.parked.lock().unwrap() = None;
    state.with_link(Controller::home)
}

/// Send the head to a spot given in the engraver's own coordinates, kept on the bed.
#[tauri::command]
fn move_to(state: State<App>, x: f64, y: f64) -> Reply<()> {
    *state.jog_target.lock().unwrap() = None;
    *state.parked.lock().unwrap() = None;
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
fn check_placement(link: &Controller, program: &Program, centre: (f64, f64)) -> Reply<()> {
    let snapshot = link.snapshot();
    if snapshot.needs_home {
        return Err("The engraver has to find its starting corner first.".into());
    }
    match link.bed() {
        Some(bed) => placement::fit(bed, centre, program.reach_x_mm, program.reach_y_mm),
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

/// Whether the prepared engraving fits on the engraver where the head is now.
#[tauri::command]
fn fits(state: State<App>) -> Reply<()> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    state.with_link(|link| check_placement(link, program, state.centre(&link.snapshot())))?
}

#[derive(Serialize)]
struct Point {
    /// The middle of the picture, in the engraver's own coordinates.
    centre_x: f64,
    centre_y: f64,
}

/// Send the head, laser off, to one of nine points of the picture's edge so its reach
/// can be checked against the piece: `across` is -1 for the left edge, 0 for the
/// middle and 1 for the right; `up` is -1 for the front, 0 and 1 for the back.
#[tauri::command]
fn show_point(state: State<App>, across: i8, up: i8) -> Reply<Point> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        let snapshot = link.snapshot();
        let centre = state.centre(&snapshot);
        check_placement(link, program, centre)?;
        let at = (
            centre.0 + across.clamp(-1, 1) as f64 * program.width_mm / 2.0,
            centre.1 + up.clamp(-1, 1) as f64 * program.height_mm / 2.0,
        );
        link.jog_to(at.0, at.1, JOG_SPEED);
        *state.parked.lock().unwrap() = Some(Parked { centre, at, when: std::time::Instant::now() });
        Ok(Point { centre_x: centre.0, centre_y: centre.1 })
    })?
}

/// Trace the outline of the prepared picture: with the laser off, or, when asked and
/// with goggles confirmed, with a faint dot. The dot's brightness is fixed here and
/// cannot be asked for from outside.
#[tauri::command]
fn show_outline(state: State<App>, faint_dot: bool, goggles_on: bool) -> Reply<()> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    if faint_dot && !goggles_on {
        return Err("Put your goggles on first: the laser will be on, dimly.".into());
    }
    let lines = job::frame(program.width_mm, program.height_mm, faint_dot.then_some(job::FAINT_DOT_POWER))?;
    state.dot_off();
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        let snapshot = link.snapshot();
        state.at_the_middle(&snapshot)?;
        check_placement(link, program, (snapshot.x, snapshot.y))?;
        link.run(JobKind::Frame, lines);
        Ok(())
    })?
}

/// Trace the edge of the piece itself, centred on the head, so the piece can be slid
/// into place under it. The faint dot follows the same rules as for the picture.
#[tauri::command]
fn show_piece_edge(state: State<App>, piece: project::Piece, faint_dot: bool, goggles_on: bool) -> Reply<()> {
    if !piece.sensible() {
        return Err("Type the size of your piece first.".into());
    }
    if faint_dot && !goggles_on {
        return Err("Put your goggles on first: the laser will be on, dimly.".into());
    }
    let lines = job::piece_edge(piece.shape, piece.width_mm, piece.height_mm, faint_dot.then_some(job::FAINT_DOT_POWER))?;
    state.dot_off();
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        let snapshot = link.snapshot();
        if snapshot.needs_home {
            return Err("The engraver has to find its starting corner first.".into());
        }
        state.at_the_middle(&snapshot)?;
        if let Some(bed) = link.bed() {
            if piece.width_mm > bed.width() || piece.height_mm > bed.height() {
                return Err("Your piece is larger than the engraver can reach, so its edge cannot be shown.".into());
            }
            placement::fit(bed, (snapshot.x, snapshot.y), piece.width_mm / 2.0, piece.height_mm / 2.0)
                .map_err(|message| message.replace("The picture would", "The edge of your piece would"))?;
        }
        link.run(JobKind::Frame, lines);
        Ok(())
    })?
}

/// Keep the faint dot lit while the head is still or moved with the arrows, so a piece
/// can be lined up under it, or put it out. Its brightness is fixed here, goggles must
/// be confirmed, and it puts itself out after [`DOT_TIME`].
#[tauri::command]
fn keep_dot(app: AppHandle, state: State<App>, on: bool, goggles_on: bool) -> Reply<()> {
    if !on {
        state.dot_off();
        return Ok(());
    }
    if !goggles_on {
        return Err("Put your goggles on first: the laser will be on, dimly.".into());
    }
    static LIGHTINGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let this = LIGHTINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    state.with_link(|link| {
        let snapshot = link.snapshot();
        if snapshot.needs_home {
            return Err("The engraver has to find its starting corner first.".to_string());
        }
        if snapshot.state != MachineState::Idle || snapshot.job.is_some() {
            return Err("Wait for the laser head to stop first.".to_string());
        }
        link.standing_dot(Some(job::STANDING_DOT_POWER.min(job::FAINT_DOT_POWER)));
        Ok(())
    })??;
    *state.dot.lock().unwrap() = Some(this);
    std::thread::spawn(move || {
        use tauri::Manager;
        std::thread::sleep(DOT_TIME);
        let state = app.state::<App>();
        if *state.dot.lock().unwrap() == Some(this) {
            state.dot_off();
        }
    });
    Ok(())
}

/// Start engraving the prepared picture.
#[tauri::command]
fn start_burn(state: State<App>) -> Reply<()> {
    let program = state.program.lock().unwrap();
    let program = program.as_ref().ok_or("Choose a picture first.")?;
    let lines = program.lines.clone();
    state.dot_off();
    *state.jog_target.lock().unwrap() = None;
    state.with_link(|link| {
        let snapshot = link.snapshot();
        state.at_the_middle(&snapshot)?;
        check_placement(link, program, (snapshot.x, snapshot.y))?;
        *state.burn_start.lock().unwrap() = Some((snapshot.x, snapshot.y));
        *state.awake.lock().unwrap() = Some(awake::Awake::hold());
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

/// What the interface knows about a project and Rust does not.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saving {
    name: String,
    #[serde(default)]
    note: String,
    choices: project::Choices,
    /// `None` when every engraver setting is as recommended.
    advanced: Option<Advanced>,
}

/// Save the picture and every choice made about it as a project file at `path`.
#[tauri::command(async)]
fn save_project(app: AppHandle, state: State<App>, path: String, saving: Saving) -> Reply<()> {
    let path = std::path::PathBuf::from(path);
    let source = state.source.lock().unwrap();
    let source = source.as_ref().ok_or("Choose a picture first.")?;
    let ready = state.ready.lock().unwrap();
    let mut open = state.project.lock().unwrap();
    // Saving again to the same file carries on its story; a new file starts one.
    let (created, history, other) = match open.as_ref() {
        Some(open) if open.path == path => (open.created.clone(), open.history.clone(), open.other.clone()),
        _ => (project::now(), Vec::new(), serde_json::Map::new()),
    };
    let manifest = project::Manifest {
        format_version: project::FORMAT_VERSION,
        app_version: app.package_info().version.to_string(),
        name: saving.name,
        created: created.clone(),
        modified: project::now(),
        picture: project::PictureEntry {
            file: project::picture_entry(&source.name),
            original_name: source.name.clone(),
        },
        choices: saving.choices,
        advanced: saving.advanced.filter(|advanced| *advanced != Advanced::default()),
        resolved: ready.as_ref().map(|ready| ready.resolved),
        result: ready.as_ref().map(|ready| ready.outcome),
        history: history.clone(),
        note: saving.note,
        other: other.clone(),
    };
    project::write(
        &path,
        &project::Contents {
            manifest,
            picture: source.bytes.clone(),
            background: state.backdrop.lock().unwrap().clone(),
            thumbnail: ready.as_ref().map(|ready| ready.thumbnail.clone()),
        },
    )?;
    *open = Some(OpenProject { path, created, history, other });
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Opened {
    name: String,
    note: String,
    picture_name: String,
    picture: PictureInfo,
    choices: project::Choices,
    /// The engraver settings to use: what was changed by hand, plus anything that has
    /// to be held by hand to engrave as it did when saved.
    advanced: Advanced,
    /// Whether PhotonFinish would recommend different settings today than were saved.
    recommendation_changed: bool,
    background: Option<String>,
    history: Vec<project::Burned>,
}

/// Open a saved project: its picture becomes the one being worked on, and everything
/// else is handed to the interface to put back.
#[tauri::command(async)]
fn open_project(app: AppHandle, state: State<App>, path: String) -> Reply<Opened> {
    use tauri::Manager;
    let path = std::path::PathBuf::from(path);
    let contents = project::read(&path)?;
    let manifest = contents.manifest;
    // The picture goes to a file of its own so it opens just as it first did.
    let folder = app
        .path()
        .app_cache_dir()
        .map_err(|_| "PhotonFinish could not open that project.".to_string())?
        .join("opened-project");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).map_err(|_| "PhotonFinish could not open that project.".to_string())?;
    let inside = project::picture_entry(&manifest.picture.file);
    let unpacked = folder.join(inside.replace("images/0", "picture"));
    std::fs::write(&unpacked, &contents.picture).map_err(|_| "PhotonFinish could not open that project.".to_string())?;
    let picture_name = if manifest.picture.original_name.is_empty() {
        manifest.picture.file.rsplit('/').next().unwrap_or_default().to_string()
    } else {
        manifest.picture.original_name.clone()
    };
    let picture = load(&state, &unpacked, picture_name.clone())?;

    // Engrave as saved, even if the material table has changed since.
    let by_hand = manifest.advanced.unwrap_or_default();
    let today = manifest
        .choices
        .material
        .as_deref()
        .and_then(materials::find)
        .zip(manifest.choices.module)
        .map(|(material, module)| (material.speed(module), material.power(module) / 10.0));
    let (advanced, recommendation_changed) = match (manifest.resolved, today) {
        (Some(saved), Some((speed, power))) => {
            let kept = saved.clamped().as_changes(speed, power);
            (kept, by_hand.resolve(speed, power) != saved.clamped())
        }
        _ => (by_hand, false),
    };

    *state.backdrop.lock().unwrap() = contents.background.clone();
    *state.project.lock().unwrap() = Some(OpenProject {
        path,
        created: manifest.created,
        history: manifest.history.clone(),
        other: manifest.other,
    });
    Ok(Opened {
        name: manifest.name,
        note: manifest.note,
        picture_name,
        picture,
        choices: project::Choices {
            appearance: manifest.choices.appearance.clamped(),
            piece: manifest.choices.piece.filter(project::Piece::sensible),
            ..manifest.choices
        },
        advanced,
        recommendation_changed,
        background: contents.background.as_deref().map(jpeg_url),
        history: manifest.history,
    })
}

/// Note in the saved project, if this work has one, that it has just been engraved.
#[tauri::command(async)]
fn record_burn(state: State<App>, minutes: f64, finished: bool) -> Reply<()> {
    let mut open = state.project.lock().unwrap();
    let Some(open) = open.as_mut() else {
        return Ok(());
    };
    let mut contents = project::read(&open.path)?;
    contents.manifest.history.push(project::Burned {
        when: project::now(),
        minutes: if minutes.is_finite() { minutes.max(0.0) } else { 0.0 },
        finished,
    });
    contents.manifest.modified = project::now();
    project::write(&open.path, &contents)?;
    open.history = contents.manifest.history;
    Ok(())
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
            set_working_area,
            list_materials,
            connect,
            disconnect,
            startup_picture,
            load_picture,
            load_background,
            forget_background,
            size_from,
            finished_look,
            fits,
            show_point,
            save_project,
            open_project,
            record_burn,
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
            show_piece_edge,
            prepare_test_card,
            keep_dot,
            start_burn,
            return_to_start,
            pause,
            resume,
            stop,
            machine_log,
        ])
        .build(tauri::generate_context!())
        .expect("PhotonFinish could not start")
        .run(|_app, _event| {
            // Closing the program hangs up on the engraver, which puts the laser out.
            if let tauri::RunEvent::Exit = &_event {
                use tauri::Manager;
                let state = _app.state::<App>();
                state.dot_off();
                *state.link.lock().unwrap() = None;
            }
            // A file double-clicked in Finder, or dropped on the icon, arrives this way.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = &_event {
                use tauri::Manager;
                let files: Vec<String> = urls
                    .iter()
                    .filter_map(|url| url.to_file_path().ok())
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                if let Some(latest) = files.last() {
                    let _ = _app.emit("open-file", latest);
                }
                _app.state::<App>().asked_to_open.lock().unwrap().extend(files);
            }
        });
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
        let shown = jpeg_url(&background_jpeg(&path.to_string_lossy()).unwrap());
        let _ = std::fs::remove_file(&path);
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(shown.strip_prefix("data:image/jpeg;base64,").expect("a JPEG the screen can show"))
            .unwrap();
        let image = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((image.width(), image.height()), (1400, 467));
    }

    #[test]
    fn something_that_is_not_a_picture_is_refused_politely() {
        let message = background_jpeg("/no/such/file.jpg").unwrap_err();
        assert!(message.contains("could not open that picture"), "{message}");
    }
}
