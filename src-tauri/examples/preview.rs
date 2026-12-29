//! Write the engraving previews for a picture to PNG files, to judge the image
//! processing by eye without opening the app.
//!
//!     cargo run --example preview -- photo.jpg out-folder [width-mm]

use photon_finish_lib::art::{self, Style};
use photon_finish_lib::job::raster::{self, DOT_MM};
use photon_finish_lib::materials::{self, Module};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, input, output, rest @ ..] = args.as_slice() else {
        eprintln!("usage: preview <picture> <output-folder> [width-mm]");
        std::process::exit(2);
    };
    let width_mm: f64 = rest.first().and_then(|w| w.parse().ok()).unwrap_or(100.0);
    let picture = art::picture::load(std::path::Path::new(input)).expect("could not open the picture");
    let columns = (width_mm / DOT_MM).round() as u32;
    let rows = (columns as f64 * picture.aspect()).round() as u32;
    let mut toned = picture.resized(columns, rows);
    toned.auto_levels();
    let wood = materials::find("wood").unwrap();
    {
        let mut coarse = picture.resized(columns / 2, rows / 2);
        coarse.auto_levels();
        let started = std::time::Instant::now();
        let drawing = art::outline::trace(&coarse, 0.0);
        let program = photon_finish_lib::job::vector::engrave(
            &drawing,
            raster::Settings {
                speed_mm_min: wood.speed(Module::FiveWatt),
                power: wood.power(Module::FiveWatt),
            },
        );
        let path = format!("{output}/outline.png");
        std::fs::write(&path, drawing.to_bitmap(DOT_MM).to_png(1400)).expect("could not write the preview");
        println!(
            "{path}: {} lines of drawing, {} instructions, about {:.1} minutes, traced in {:.1?}",
            drawing.strokes.len(),
            program.lines.len(),
            program.seconds / 60.0,
            started.elapsed()
        );
    }
    for (name, style) in [("photo", Style::Photo), ("bold", Style::Bold)] {
        let bitmap = art::dither::dots(&toned, style);
        let program = raster::engrave(
            &bitmap,
            raster::Settings {
                speed_mm_min: wood.speed(Module::FiveWatt),
                power: wood.power(Module::FiveWatt),
            },
        );
        let path = format!("{output}/{name}.png");
        std::fs::write(&path, bitmap.to_png(1400)).expect("could not write the preview");
        println!(
            "{path}: {:.0} x {:.0} mm, {} lines, about {:.0} minutes",
            program.width_mm,
            program.height_mm,
            program.lines.len(),
            program.seconds / 60.0
        );
    }
}
