//! Ready-made designs: SVG files such as logos and lettering, and Silhouette Studio
//! files, which are turned into SVG as they are opened (see [`super::studio3`]).
//!
//! A photograph has to be interpreted before it can be engraved. A design does not: it
//! already says exactly which shapes are wanted. So it is kept as shapes, drawn afresh
//! at whatever size is asked for (never enlarged from a small copy), and its own lines
//! can be followed directly by the laser.
//!
//! Reading and drawing the file is done by the `resvg` library.

use super::outline::{flatten, Drawing};
use super::picture::Picture;
use super::studio3;
use resvg::tiny_skia::{self, PathSegment, Pixmap, Point, Transform};
use resvg::usvg;
use std::path::Path;

/// How far a followed line may stray from the design's curve, as a share of the
/// design's width. At the widest the engraver can go this is 0.03 mm.
const FLATNESS: f64 = 0.03 / 400.0;
/// Size of the small copy used to look at a design's tones when it is opened.
const GLANCE: u32 = 256;

const UNREADABLE: &str = "PhotonFinish could not open that design. It needs to be an SVG file or a Silhouette Studio file.";
const NO_SHAPES: &str = "PhotonFinish could not find any shapes in that Silhouette Studio file.";
const EMPTY: &str = "That design has nothing in it to engrave.";

pub struct Design {
    tree: usvg::Tree,
    /// The part of the page the design's shapes cover, in the file's own units.
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    /// The design is drawn only in pale colours (a white logo meant for a dark
    /// background, say), so its shape is engraved rather than its colour.
    pale: bool,
    /// The design is drawn in lines too fine to show when filled in, as files made for
    /// cutting often are. It can only be engraved by following its lines.
    fine: bool,
    /// Every line in the design. The design's width is 1 and y runs down.
    lines: Vec<Vec<[f64; 2]>>,
}

/// Whether a file should be opened as a design rather than as a picture.
pub fn is_design(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| ["svg", "svgz", "studio3"].iter().any(|known| e.eq_ignore_ascii_case(known)))
}

pub fn open(path: &Path) -> Result<Design, String> {
    let data = std::fs::read(path).map_err(|_| UNREADABLE.to_string())?;
    read(&data)
}

pub fn read(data: &[u8]) -> Result<Design, String> {
    let converted;
    let data = if studio3::is_studio3(data) {
        converted = studio3::to_svg(data).ok_or(NO_SHAPES)?;
        converted.as_bytes()
    } else {
        data
    };
    // Lettering that was left as text needs the computer's fonts to take shape.
    // Finding them all takes a moment, so it is done once.
    static FONTS: std::sync::OnceLock<usvg::FontdbResolver> = std::sync::OnceLock::new();
    let resolvers = usvg::Resolvers {
        font: FONTS.get_or_init(usvg::FontdbResolver::system),
        ..usvg::Resolvers::default()
    };
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &resolvers).map_err(|_| UNREADABLE.to_string())?;
    let bounds = tree.root().abs_layer_bounding_box().ok_or(EMPTY)?;

    let mut design = Design {
        left: bounds.x(),
        top: bounds.y(),
        width: bounds.width(),
        height: bounds.height(),
        pale: false,
        fine: false,
        lines: Vec::new(),
        tree,
    };
    let mut lines = Vec::new();
    design.collect(design.tree.root(), &mut lines);
    design.lines = lines;

    // Look at a small copy to see what is there.
    let (columns, rows) = if design.aspect() > 1.0 {
        (((GLANCE as f64 / design.aspect()).round() as u32).max(1), GLANCE)
    } else {
        (GLANCE, ((GLANCE as f64 * design.aspect()).round() as u32).max(1))
    };
    let pixmap = design.draw(columns, rows).ok_or(EMPTY)?;
    let (mut drawn, mut dark) = (false, false);
    for pixel in pixmap.pixels() {
        if pixel.alpha() > 32 {
            drawn = true;
            dark |= brightness(pixel) < 0.5;
        }
    }
    if !drawn && design.lines.is_empty() {
        return Err(EMPTY.into());
    }
    design.fine = !drawn;
    design.pale = drawn && !dark;
    Ok(design)
}

/// Brightness of a pixel laid over white paper: 0.0 is black, 1.0 is white.
fn brightness(pixel: &tiny_skia::PremultipliedColorU8) -> f32 {
    // The colours are stored already multiplied by how solid the pixel is.
    let [r, g, b, a] = [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()].map(|c| c as f32 / 255.0);
    (0.2126 * r + 0.7152 * g + 0.0722 * b + (1.0 - a)).clamp(0.0, 1.0)
}

impl Design {
    /// Height divided by width.
    pub fn aspect(&self) -> f64 {
        self.height as f64 / self.width as f64
    }

    /// Whether following its lines is the only way to engrave this design.
    pub fn lines_only(&self) -> bool {
        self.fine
    }

    fn draw(&self, columns: u32, rows: u32) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(columns, rows)?;
        let transform = Transform::from_translate(-self.left, -self.top)
            .post_scale(columns as f32 / self.width, rows as f32 / self.height);
        resvg::render(&self.tree, transform, &mut pixmap.as_mut());
        Some(pixmap)
    }

    /// The design drawn at exactly `columns` × `rows` dots.
    pub fn picture(&self, columns: u32, rows: u32) -> Picture {
        let luma = match self.draw(columns, rows) {
            Some(pixmap) => pixmap
                .pixels()
                .iter()
                .map(|pixel| {
                    if self.pale {
                        1.0 - pixel.alpha() as f32 / 255.0
                    } else {
                        brightness(pixel)
                    }
                })
                .collect(),
            None => vec![1.0; columns as usize * rows as usize],
        };
        Picture {
            width: columns,
            height: rows,
            luma,
        }
    }

    /// The design's own lines at a given width, for the laser to follow.
    pub fn drawing(&self, width_mm: f64) -> Drawing {
        Drawing {
            width_mm,
            height_mm: width_mm * self.aspect(),
            strokes: self
                .lines
                .iter()
                .map(|line| line.iter().map(|p| [p[0] * width_mm, p[1] * width_mm]).collect())
                .collect(),
        }
    }

    fn collect(&self, group: &usvg::Group, lines: &mut Vec<Vec<[f64; 2]>>) {
        for node in group.children() {
            match node {
                usvg::Node::Group(group) => self.collect(group, lines),
                usvg::Node::Text(text) => self.collect(text.flattened(), lines),
                usvg::Node::Path(path) if path.is_visible() => self.follow(path, lines),
                // A photograph placed inside a design has no lines to follow.
                _ => {}
            }
        }
    }

    /// Add the edges of one shape to `lines`.
    fn follow(&self, path: &usvg::Path, lines: &mut Vec<Vec<[f64; 2]>>) {
        let transform = path.abs_transform();
        let place = |mut point: Point| {
            transform.map_point(&mut point);
            [
                ((point.x - self.left) / self.width) as f64,
                ((point.y - self.top) / self.width) as f64,
            ]
        };
        fn finish(line: &mut Vec<[f64; 2]>, lines: &mut Vec<Vec<[f64; 2]>>) {
            if line.len() > 1 {
                lines.push(std::mem::take(line));
            } else {
                line.clear();
            }
        }
        let mut line: Vec<[f64; 2]> = Vec::new();
        // Where the shape being drawn began.
        let mut start = [0.0; 2];
        for segment in path.data().segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    finish(&mut line, lines);
                    start = place(p);
                    line.push(start);
                }
                PathSegment::LineTo(p) => line.push(place(p)),
                PathSegment::QuadTo(c, p) => {
                    let Some(&from) = line.last() else { continue };
                    let (c, to) = (place(c), place(p));
                    // The same curve written with two control points.
                    let lean = |a: [f64; 2]| [a[0] + (c[0] - a[0]) * 2.0 / 3.0, a[1] + (c[1] - a[1]) * 2.0 / 3.0];
                    flatten(from, lean(from), lean(to), to, FLATNESS, &mut line);
                }
                PathSegment::CubicTo(c1, c2, p) => {
                    let Some(&from) = line.last() else { continue };
                    flatten(from, place(c1), place(c2), place(p), FLATNESS, &mut line);
                }
                PathSegment::Close => {
                    line.push(start);
                    finish(&mut line, lines);
                    // Anything drawn next carries on from where the shape began.
                    line.push(start);
                }
            }
        }
        finish(&mut line, lines);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(body: &str) -> Design {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100" viewBox="0 0 200 100">{body}</svg>"#);
        read(svg.as_bytes()).expect("the test design opens")
    }

    #[test]
    fn a_design_is_measured_by_what_is_drawn_not_by_its_page() {
        // A 40 × 20 box somewhere on a 200 × 100 page.
        let design = design(r#"<rect x="100" y="30" width="40" height="20" fill="black"/>"#);
        assert!((design.aspect() - 0.5).abs() < 1e-6);
        let picture = design.picture(40, 20);
        assert!(picture.luma.iter().all(|&v| v < 0.05), "the box fills the whole picture");
    }

    #[test]
    fn it_is_drawn_sharp_at_any_size() {
        let design = design(r#"<rect x="0" y="0" width="100" height="100" fill="black"/><rect x="100" y="0" width="100" height="100" fill="white"/>"#);
        for columns in [20, 400, 3000] {
            let picture = design.picture(columns, columns / 2);
            let row = &picture.luma[..columns as usize];
            // Black on the left, white on the right, and no grey smear between.
            assert!(row[columns as usize / 2 - 2] < 0.05 && row[columns as usize / 2 + 1] > 0.95);
        }
    }

    #[test]
    fn empty_space_is_left_unburned() {
        let design = design(r#"<rect x="0" y="0" width="50" height="100" fill="black"/><rect x="150" y="0" width="50" height="100" fill="black"/>"#);
        let picture = design.picture(200, 100);
        assert!(picture.luma[100] > 0.95, "the gap in the middle is see-through");
        assert!(picture.luma[10] < 0.05);
    }

    #[test]
    fn a_pale_design_is_engraved_by_its_shape() {
        let design = design(r#"<circle cx="100" cy="50" r="40" fill="white"/>"#);
        assert!(design.pale && !design.lines_only());
        let picture = design.picture(80, 80);
        assert!(picture.luma[40 * 80 + 40] < 0.05, "the middle of the white circle burns");
        assert!(picture.luma[0] > 0.95, "the corner outside it does not");
    }

    #[test]
    fn its_lines_follow_the_shapes_exactly() {
        let design = design(r#"<rect x="20" y="10" width="100" height="50" fill="none" stroke="black" stroke-width="0.01"/>"#);
        assert!(design.lines_only(), "a hairline cannot be filled in");
        let drawing = design.drawing(100.0);
        assert_eq!(drawing.strokes.len(), 1);
        let stroke = &drawing.strokes[0];
        assert_eq!(stroke.first(), stroke.last(), "a closed shape ends where it began");
        assert!((drawing.length_mm() - 300.0).abs() < 0.5, "{}", drawing.length_mm());
        assert!((drawing.height_mm - 50.0).abs() < 0.1);
        for p in stroke {
            assert!(p[0] > -0.1 && p[0] < 100.1 && p[1] > -0.1 && p[1] < 50.1, "{p:?}");
        }
    }

    #[test]
    fn curves_are_followed_closely() {
        let design = design(r#"<circle cx="100" cy="50" r="40" fill="black"/>"#);
        let drawing = design.drawing(80.0);
        let around = std::f64::consts::TAU * 40.0;
        assert!((drawing.length_mm() - around).abs() < 0.2, "{}", drawing.length_mm());
        for p in &drawing.strokes[0] {
            let from_middle = (p[0] - 40.0).hypot(p[1] - 40.0);
            assert!((from_middle - 40.0).abs() < 0.05, "{from_middle}");
        }
    }

    #[test]
    fn shapes_that_were_moved_or_turned_are_followed_where_they_appear() {
        let design = design(r#"<g transform="translate(100 0) scale(2)"><path d="M0 0 L50 0 L50 50 Z" fill="black"/></g>"#);
        let drawing = design.drawing(100.0);
        let stroke = &drawing.strokes[0];
        assert!((stroke[1][0] - 100.0).abs() < 0.01 && stroke[1][1].abs() < 0.01, "{:?}", stroke[1]);
        assert!((stroke[2][1] - 100.0).abs() < 0.01);
    }

    #[test]
    fn a_shape_with_a_hole_gives_both_edges() {
        let design = design(r#"<path fill-rule="evenodd" d="M0 0 H100 V100 H0 Z M25 25 H75 V75 H25 Z" fill="black"/>"#);
        assert_eq!(design.drawing(50.0).strokes.len(), 2);
    }

    #[test]
    fn hidden_shapes_are_not_followed() {
        let design = design(r#"<rect width="50" height="50" fill="black"/><rect x="60" width="50" height="50" fill="black" visibility="hidden"/>"#);
        assert_eq!(design.drawing(50.0).strokes.len(), 1);
    }

    #[test]
    fn lettering_becomes_shapes() {
        let design = design(r#"<text x="10" y="70" font-size="60" font-family="Helvetica, Arial, sans-serif">Hi</text>"#);
        assert!(design.drawing(50.0).strokes.len() >= 3, "H, the stem of i and its dot");
        let picture = design.picture(100, (100.0 * design.aspect()) as u32);
        assert!(picture.luma.iter().any(|&v| v < 0.1));
    }

    #[test]
    fn files_that_are_not_designs_are_refused_politely() {
        assert_eq!(read(b"not a design").err().as_deref(), Some(UNREADABLE));
        let blank = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#;
        assert_eq!(read(blank.as_bytes()).err().as_deref(), Some(EMPTY));
    }

    #[test]
    fn designs_are_told_apart_from_pictures_by_their_name() {
        assert!(is_design(Path::new("/a/Logo.SVG")));
        assert!(!is_design(Path::new("/a/photo.jpeg")));
        assert!(!is_design(Path::new("/a/svg")));
    }
}
