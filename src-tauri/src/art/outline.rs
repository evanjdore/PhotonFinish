//! Turning a picture into lines for the laser to follow, like a pen drawing.
//!
//! A line belongs wherever the picture is darker than its surroundings: along a pen
//! stroke, or on the dark side of an edge. Those places are found by comparing a
//! slightly blurred copy of the picture with a more blurred one (a "difference of
//! Gaussians", Marr & Hildreth 1980), which leaves thin dark bands. VTracer's line-art
//! tracer then turns each band into a single smooth line down its middle.

use super::picture::Picture;
use super::Bitmap;
use vtracer::ir::PathCmd;
use vtracer::{Clustering, ColorImage, Config, FitMode, Preset};

/// Size of one traced pixel, millimetres. Coarser than the engraver's 0.1 mm dots:
/// lines are smooth curves afterwards, and tracing fewer pixels drops photo grain.
pub const TRACE_MM: f64 = 0.2;

/// Blur that removes grain before looking for edges, in traced pixels.
const FINE_BLUR: f64 = 1.0;
/// Blur that stands for "the surroundings" of a pixel, in traced pixels. Dark marks up
/// to about twice this wide are drawn as one line; anything wider as an outline.
const BROAD_BLUR: f64 = 3.0;
/// How much darker than its surroundings a pixel must be to count as part of a line,
/// as a share of the full black-to-white range.
const CONTRAST: f32 = 0.025;
/// Lines shorter than this are specks rather than drawing, millimetres.
const SHORTEST_LINE_MM: f64 = 2.0;
/// How far a drawn line may stray from the traced curve, millimetres.
const FLATNESS_MM: f64 = 0.03;

/// Lines to engrave. Points are in millimetres from the picture's top-left corner,
/// with y running down.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub width_mm: f64,
    pub height_mm: f64,
    pub strokes: Vec<Vec<[f64; 2]>>,
}

impl Drawing {
    /// Total length of every line, millimetres.
    pub fn length_mm(&self) -> f64 {
        self.strokes.iter().map(|stroke| length(stroke)).sum()
    }

    /// The drawing as dots, for showing on screen.
    pub fn to_bitmap(&self, dot_mm: f64) -> Bitmap {
        let width = (self.width_mm / dot_mm).round().max(1.0) as usize;
        let height = (self.height_mm / dot_mm).round().max(1.0) as usize;
        let mut burn = vec![false; width * height];
        let mut stamp = |x: f64, y: f64| {
            // A two-dot pen, about the width of the mark the laser leaves.
            let (cx, cy) = ((x / dot_mm).round() as isize, (y / dot_mm).round() as isize);
            for (dx, dy) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
                let (px, py) = (cx + dx, cy + dy);
                if px >= 0 && py >= 0 && (px as usize) < width && (py as usize) < height {
                    burn[py as usize * width + px as usize] = true;
                }
            }
        };
        for stroke in &self.strokes {
            for pair in stroke.windows(2) {
                let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
                let steps = ((x1 - x0).hypot(y1 - y0) / (dot_mm / 2.0)).ceil().max(1.0) as usize;
                for step in 0..=steps {
                    let t = step as f64 / steps as f64;
                    stamp(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                }
            }
        }
        Bitmap { width, height, burn }
    }
}

fn length(stroke: &[[f64; 2]]) -> f64 {
    stroke.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum()
}

/// Find the lines in a picture whose pixels are each [`TRACE_MM`] across. `detail`
/// runs from -3 (only the strongest lines) to 3 (faint ones too); 0 is normal.
pub fn trace(picture: &Picture, detail: f32) -> Drawing {
    trace_keeping(picture, detail, SHORTEST_LINE_MM)
}

/// As [`trace`], leaving out lines shorter than `shortest_mm` as specks.
pub fn trace_keeping(picture: &Picture, detail: f32, shortest_mm: f64) -> Drawing {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let ink = edges(width, height, &picture.luma, CONTRAST * 0.7f32.powf(detail.clamp(-3.0, 3.0)));
    let mut drawing = Drawing {
        width_mm: width as f64 * TRACE_MM,
        height_mm: height as f64 * TRACE_MM,
        strokes: Vec::new(),
    };
    if !ink.iter().any(|&i| i) {
        return drawing;
    }

    let mut pixels = Vec::with_capacity(ink.len() * 4);
    for &i in &ink {
        let v = if i { 0 } else { 255 };
        pixels.extend_from_slice(&[v, v, v, 255]);
    }
    let image = ColorImage { pixels, width, height };
    let mut config = Config::from_preset(Preset::Bw);
    config.clustering = Clustering::Binary;
    config.mode = FitMode::LineArt;
    let Ok(traced) = config.build().and_then(|pipeline| pipeline.run(&image)) else {
        return drawing;
    };

    let flatness = FLATNESS_MM / TRACE_MM;
    for shape in traced.shapes.iter().filter(|shape| shape.stroke.is_some()) {
        for subpath in &shape.path.subpaths {
            let mut stroke: Vec<[f64; 2]> = Vec::new();
            for command in &subpath.commands {
                match *command {
                    PathCmd::MoveTo(p) | PathCmd::LineTo(p) => stroke.push([p.x, p.y]),
                    PathCmd::CubicTo(c1, c2, end) => {
                        let Some(&start) = stroke.last() else { continue };
                        flatten(start, [c1.x, c1.y], [c2.x, c2.y], [end.x, end.y], flatness, &mut stroke);
                    }
                    PathCmd::Close => {
                        if let Some(&first) = stroke.first() {
                            stroke.push(first);
                        }
                    }
                }
            }
            for point in &mut stroke {
                point[0] = (point[0] * TRACE_MM).clamp(0.0, drawing.width_mm);
                point[1] = (point[1] * TRACE_MM).clamp(0.0, drawing.height_mm);
            }
            stroke.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02);
            if stroke.len() >= 2 && length(&stroke) >= shortest_mm {
                drawing.strokes.push(stroke);
            }
        }
    }
    drawing
}

/// The pixels that are darker than their surroundings by more than `contrast`.
fn edges(width: usize, height: usize, luma: &[f32], contrast: f32) -> Vec<bool> {
    let fine = blurred(width, height, luma, FINE_BLUR);
    let broad = blurred(width, height, luma, BROAD_BLUR);
    fine.iter().zip(&broad).map(|(f, b)| f - b < -contrast).collect()
}

/// A Gaussian blur. Beyond the picture's border counts as more of the border pixel, so
/// the border itself is never mistaken for an edge.
fn blurred(width: usize, height: usize, values: &[f32], sigma: f64) -> Vec<f32> {
    let reach = (sigma * 3.0).ceil() as isize;
    let mut weights: Vec<f32> = (-reach..=reach).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
    let total: f32 = weights.iter().sum();
    weights.iter_mut().for_each(|w| *w /= total);

    let pass = |source: &[f32], along_x: bool| {
        let mut out = vec![0.0f32; source.len()];
        for y in 0..height {
            for x in 0..width {
                let mut sum = 0.0;
                for (k, weight) in weights.iter().enumerate() {
                    let shift = k as isize - reach;
                    let (sx, sy) = if along_x {
                        ((x as isize + shift).clamp(0, width as isize - 1) as usize, y)
                    } else {
                        (x, (y as isize + shift).clamp(0, height as isize - 1) as usize)
                    };
                    sum += source[sy * width + sx] * weight;
                }
                out[y * width + x] = sum;
            }
        }
        out
    };
    pass(&pass(values, true), false)
}

/// Add the points of a cubic Bézier curve (all but its start) to `out`, splitting it
/// in half until each piece is within `flatness` of a straight line.
pub(crate) fn flatten(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], flatness: f64, out: &mut Vec<[f64; 2]>) {
    fn split(p0: [f64; 2], p1: [f64; 2], p2: [f64; 2], p3: [f64; 2], flatness: f64, depth: u32, out: &mut Vec<[f64; 2]>) {
        // How far the control points sit from the straight line between the ends.
        let (dx, dy) = (p3[0] - p0[0], p3[1] - p0[1]);
        let chord = dx.hypot(dy);
        let off = |p: [f64; 2]| {
            if chord < 1e-9 {
                (p[0] - p0[0]).hypot(p[1] - p0[1])
            } else {
                ((p[0] - p0[0]) * dy - (p[1] - p0[1]) * dx).abs() / chord
            }
        };
        if depth >= 12 || off(p1).max(off(p2)) <= flatness {
            out.push(p3);
            return;
        }
        let mid = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let (a, b, c) = (mid(p0, p1), mid(p1, p2), mid(p2, p3));
        let (ab, bc) = (mid(a, b), mid(b, c));
        let middle = mid(ab, bc);
        split(p0, a, ab, middle, flatness, depth + 1, out);
        split(middle, bc, c, p3, flatness, depth + 1, out);
    }
    split(p0, p1, p2, p3, flatness, 0, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white picture with dark pixels wherever `dark(x, y)` says.
    fn picture(width: u32, height: u32, dark: impl Fn(u32, u32) -> bool) -> Picture {
        let mut luma = Vec::new();
        for y in 0..height {
            for x in 0..width {
                luma.push(if dark(x, y) { 0.0 } else { 1.0 });
            }
        }
        Picture { width, height, luma }
    }

    #[test]
    fn a_blank_picture_has_no_lines() {
        assert!(trace(&picture(50, 50, |_, _| false), 0.0).strokes.is_empty());
        assert!(trace(&picture(50, 50, |_, _| true), 0.0).strokes.is_empty());
    }

    #[test]
    fn a_thin_mark_becomes_one_line_down_its_middle() {
        // A 3-pixel-thick horizontal bar, 80 pixels (16 mm) long.
        let drawing = trace(&picture(100, 40, |x, y| (10..90).contains(&x) && (19..22).contains(&y)), 0.0);
        assert_eq!(drawing.strokes.len(), 1, "{:?}", drawing.strokes);
        let total = drawing.length_mm();
        assert!((14.0..=16.5).contains(&total), "length {total}");
        for point in &drawing.strokes[0] {
            assert!((point[1] - 20.5 * TRACE_MM).abs() < 0.3, "strayed to {point:?}");
        }
    }

    #[test]
    fn a_solid_shape_is_drawn_as_its_outline() {
        // A filled 60-pixel (12 mm) square: one closed line of about 4 x 12 mm.
        let drawing = trace(&picture(100, 100, |x, y| (20..80).contains(&x) && (20..80).contains(&y)), 0.0);
        let total = drawing.length_mm();
        assert!((40.0..=49.0).contains(&total), "length {total}");
        // Nothing is drawn across the middle of the square.
        for point in drawing.strokes.iter().flatten() {
            let (x, y) = (point[0] / TRACE_MM, point[1] / TRACE_MM);
            let inside = (27.0..73.0).contains(&x) && (27.0..73.0).contains(&y);
            assert!(!inside, "line through the middle at {point:?}");
        }
    }

    #[test]
    fn a_soft_edge_in_a_photograph_still_gets_a_line() {
        // Mid-grey on the left fading to light grey on the right over a few pixels.
        let mut picture = picture(80, 60, |_, _| false);
        for y in 0..60 {
            for x in 0..80 {
                let t = ((x as f32 - 38.0) / 4.0).clamp(0.0, 1.0);
                picture.luma[y * 80 + x] = 0.35 + 0.45 * t;
            }
        }
        let drawing = trace(&picture, 0.0);
        assert_eq!(drawing.strokes.len(), 1, "{:?}", drawing.strokes);
        for point in &drawing.strokes[0] {
            assert!((6.5..9.0).contains(&point[0]), "strayed to {point:?}");
        }
    }

    #[test]
    fn more_detail_finds_fainter_lines() {
        // A faint 3-pixel bar, only a little darker than the paper.
        let faint = picture(100, 40, |_, _| false);
        let mut faint = faint;
        for y in 19..22 {
            for x in 10..90 {
                faint.luma[y * 100 + x] = 0.96;
            }
        }
        assert!(trace(&faint, 0.0).strokes.is_empty());
        assert_eq!(trace(&faint, 3.0).strokes.len(), 1);
    }

    #[test]
    fn specks_are_left_out() {
        let drawing = trace(&picture(60, 60, |x, y| (30..33).contains(&x) && (30..33).contains(&y)), 0.0);
        assert!(drawing.strokes.is_empty());
    }

    #[test]
    fn every_line_stays_inside_the_picture() {
        let drawing = trace(&picture(80, 60, |x, y| (x / 9 + y / 7) % 2 == 0), 0.0);
        assert!(!drawing.strokes.is_empty());
        for point in drawing.strokes.iter().flatten() {
            assert!((0.0..=drawing.width_mm).contains(&point[0]) && (0.0..=drawing.height_mm).contains(&point[1]));
        }
    }

    #[test]
    fn the_preview_marks_where_the_lines_are() {
        let drawing = Drawing {
            width_mm: 10.0,
            height_mm: 10.0,
            strokes: vec![vec![[1.0, 5.0], [9.0, 5.0]]],
        };
        let bitmap = drawing.to_bitmap(0.1);
        assert_eq!((bitmap.width, bitmap.height), (100, 100));
        assert!(bitmap.burn[50 * 100 + 50]);
        assert!(!bitmap.burn[20 * 100 + 50]);
    }
}
