//! Designs saved by Silhouette Studio as `.studio3` files.
//!
//! The format is Silhouette's own and is not published. What is here was worked out by
//! looking at a file: among everything else it holds, each shape is stored as a block
//! of outlines, and each outline as a list of points in millimetres on the page, every
//! point with up to two curve handles. Those blocks check themselves (their lengths
//! have to add up), so they are found by looking for them, and the rest of the file is
//! left alone.
//!
//! Only the outlines are read. Colours, fills and line styles are not, so a design
//! comes out as the lines a cutting machine would follow. Lettering is stored already
//! turned into shapes, so it needs no fonts.

/// How every `.studio3` file begins.
const MAGIC: &[u8] = b"silhouette";
/// Nothing on a cutting mat is further than this from its corner, mm.
const FARTHEST: f32 = 5000.0;

/// A corner or curve point: where it is, and the curve handles either side of it,
/// measured from the point.
struct Node {
    at: [f32; 2],
    before: Option<[f32; 2]>,
    after: Option<[f32; 2]>,
}

struct Outline {
    nodes: Vec<Node>,
}

/// Whether the data is a `.studio3` file at all.
pub fn is_studio3(data: &[u8]) -> bool {
    data.starts_with(MAGIC)
}

/// The file's shapes as an SVG drawing of thin black lines, or `None` when no shapes
/// could be found in it.
pub fn to_svg(data: &[u8]) -> Option<String> {
    let shapes = shapes(data);
    let points = || shapes.iter().flatten().flat_map(|outline| &outline.nodes).map(|node| node.at);
    let (mut left, mut top, mut right, mut bottom) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for [x, y] in points() {
        left = left.min(x);
        top = top.min(y);
        right = right.max(x);
        bottom = bottom.max(y);
    }
    if shapes.is_empty() || right <= left || bottom <= top {
        return None;
    }
    // Room for curves that bulge a little past their points.
    let margin = 0.02 * (right - left).max(bottom - top);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}"><g fill="none" stroke="black" stroke-width="0.01">"#,
        left - margin,
        top - margin,
        right - left + 2.0 * margin,
        bottom - top + 2.0 * margin,
    );
    for shape in &shapes {
        svg.push_str(r#"<path d=""#);
        for outline in shape {
            write_outline(&mut svg, outline);
        }
        svg.push_str(r#""/>"#);
    }
    svg.push_str("</g></svg>");
    Some(svg)
}

fn write_outline(svg: &mut String, outline: &Outline) {
    use std::fmt::Write;
    let nodes = &outline.nodes;
    let _ = write!(svg, "M{} {}", nodes[0].at[0], nodes[0].at[1]);
    // Every outline seen so far is a closed one, so each ends where it began.
    for i in 1..=nodes.len() {
        let (from, to) = (&nodes[i - 1], &nodes[i % nodes.len()]);
        if from.after.is_none() && to.before.is_none() {
            if i < nodes.len() {
                let _ = write!(svg, "L{} {}", to.at[0], to.at[1]);
            }
            continue;
        }
        let [ax, ay] = from.after.unwrap_or([0.0, 0.0]);
        let [bx, by] = to.before.unwrap_or([0.0, 0.0]);
        let _ = write!(
            svg,
            "C{} {} {} {} {} {}",
            from.at[0] + ax,
            from.at[1] + ay,
            to.at[0] + bx,
            to.at[1] + by,
            to.at[0],
            to.at[1]
        );
    }
    svg.push('Z');
}

/// Every block of outlines in the file, in the order they are stored.
fn shapes(data: &[u8]) -> Vec<Vec<Outline>> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < data.len() {
        match shape_at(data, at) {
            Some((shape, end)) => {
                found.push(shape);
                at = end;
            }
            None => at += 1,
        }
    }
    found
}

/// A block of outlines starting exactly at `start`, and where it ends.
///
/// A block is a 1, its length, how many outlines follow the first, and the length of
/// the first outline; then the outlines, each followed by four more bytes (the length
/// of the next outline, or an ending after the last).
fn shape_at(data: &[u8], start: usize) -> Option<(Vec<Outline>, usize)> {
    let mut read = Reader { data, at: start };
    if read.byte()? != 1 {
        return None;
    }
    let length = read.count()?;
    let end = read.at.checked_add(length)?;
    if length < 16 || end > data.len() {
        return None;
    }
    let mut read = Reader { data: &data[..end], at: read.at };
    let more = read.count()?;
    let mut length = read.count()?;
    let mut outlines = Vec::new();
    for _ in 0..=more {
        let expected_end = read.at.checked_add(length)?;
        outlines.push(outline(&mut read)?);
        // The four bytes after an outline are counted as part of it.
        length = read.count()?;
        if read.at != expected_end {
            return None;
        }
    }
    (read.at == end).then_some((outlines, end))
}

/// One outline: a 1, one less than its number of points, then the points.
fn outline(read: &mut Reader) -> Option<Outline> {
    if read.byte()? != 1 {
        return None;
    }
    let count = read.count()?.checked_add(1)?;
    // Each point takes at least ten bytes, so a count the data cannot hold is not one.
    if count < 2 || count > read.data.len() / 10 {
        return None;
    }
    let mut nodes = Vec::with_capacity(count);
    for _ in 0..count {
        let at = read.pair()?;
        let before = read.handle()?;
        let after = read.handle()?;
        nodes.push(Node { at, before, after });
    }
    Some(Outline { nodes })
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self.data.get(self.at..self.at.checked_add(N)?)?;
        self.at += N;
        bytes.try_into().ok()
    }

    fn byte(&mut self) -> Option<u8> {
        self.take::<1>().map(|[byte]| byte)
    }

    fn count(&mut self) -> Option<usize> {
        self.take().map(|bytes| u32::from_le_bytes(bytes) as usize)
    }

    /// Two numbers that could be a place on a cutting mat.
    fn pair(&mut self) -> Option<[f32; 2]> {
        let x = f32::from_le_bytes(self.take()?);
        let y = f32::from_le_bytes(self.take()?);
        (x.is_finite() && y.is_finite() && x.abs() < FARTHEST && y.abs() < FARTHEST).then_some([x, y])
    }

    /// A curve handle: a 0 for none, or a 1 and its two numbers.
    fn handle(&mut self) -> Option<Option<[f32; 2]>> {
        match self.byte()? {
            0 => Some(None),
            1 => self.pair().map(Some),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(bytes: &mut Vec<u8>, x: f32, y: f32, after: Option<[f32; 2]>) {
        bytes.extend(x.to_le_bytes());
        bytes.extend(y.to_le_bytes());
        bytes.push(0);
        match after {
            Some([dx, dy]) => {
                bytes.push(1);
                bytes.extend(dx.to_le_bytes());
                bytes.extend(dy.to_le_bytes());
            }
            None => bytes.push(0),
        }
    }

    /// An outline as it is stored, without the four bytes that follow it.
    fn stored_outline(points: &[(f32, f32, Option<[f32; 2]>)]) -> Vec<u8> {
        let mut bytes = vec![1];
        bytes.extend((points.len() as u32 - 1).to_le_bytes());
        for &(x, y, after) in points {
            point(&mut bytes, x, y, after);
        }
        bytes
    }

    fn stored_shape(outlines: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend((outlines.len() as u32 - 1).to_le_bytes());
        for (i, outline) in outlines.iter().enumerate() {
            body.extend((outline.len() as u32 + 4).to_le_bytes());
            body.extend(outline);
            if i + 1 == outlines.len() {
                body.extend([1, 0x16, 0xac, 0]);
            }
        }
        // The last four bytes stand where the next outline's length would be, so the
        // lengths written above for the others are already in place between them.
        let mut shape = vec![1];
        shape.extend((body.len() as u32).to_le_bytes());
        shape.extend(body);
        shape
    }

    fn file(shapes: &[Vec<u8>]) -> Vec<u8> {
        let mut data = b"silhouette05;\x00\x01\x00\x00\x00 some other things \x01\x02".to_vec();
        for shape in shapes {
            data.extend(shape);
            data.extend(b"\x00\x00\x80\x3f in between \x01");
        }
        data
    }

    #[test]
    fn finds_a_shape_among_other_things() {
        let square = stored_outline(&[(10.0, 10.0, None), (30.0, 10.0, None), (30.0, 20.0, None), (10.0, 20.0, None)]);
        let data = file(&[stored_shape(&[square])]);
        assert!(is_studio3(&data));
        let found = shapes(&data);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].len(), 1);
        assert_eq!(found[0][0].nodes.len(), 4);
        let svg = to_svg(&data).unwrap();
        assert!(svg.contains("M10 10L30 10L30 20L10 20Z"), "{svg}");
    }

    #[test]
    fn a_shape_with_a_hole_keeps_both_outlines_and_its_curves() {
        let outer = stored_outline(&[(0.0, 0.0, Some([5.0, 0.0])), (40.0, 0.0, None), (20.0, 30.0, None)]);
        let hole = stored_outline(&[(15.0, 5.0, None), (25.0, 5.0, None), (20.0, 12.0, None)]);
        let data = file(&[stored_shape(&[outer, hole])]);
        let found = shapes(&data);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].len(), 2);
        let svg = to_svg(&data).unwrap();
        assert!(svg.contains("M0 0C5 0 40 0 40 0"), "{svg}");
        assert_eq!(svg.matches('Z').count(), 2);
    }

    #[test]
    fn a_file_with_no_shapes_gives_nothing() {
        assert!(to_svg(&file(&[])).is_none());
        assert!(to_svg(b"silhouette05;").is_none());
        assert!(!is_studio3(b"<svg/>"));
    }

    #[test]
    fn damaged_lengths_do_not_read_past_the_end() {
        let square = stored_outline(&[(10.0, 10.0, None), (30.0, 10.0, None), (30.0, 20.0, None), (10.0, 20.0, None)]);
        let data = file(&[stored_shape(&[square])]);
        for cut in 0..data.len() {
            let _ = to_svg(&data[..cut]);
        }
        let mut wild = data.clone();
        for i in (0..wild.len()).step_by(3) {
            wild[i] = 0xff;
            let _ = to_svg(&wild);
        }
    }

    /// The file this was worked out from: the word "Test" inside a five-sided shape.
    /// It is not kept with the code, so this only runs where someone has a copy.
    #[test]
    fn reads_a_real_file() {
        let Ok(data) = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/test.studio3")) else {
            return;
        };
        let data = &data[..];
        let found = shapes(data);
        // T, e, s, t and the shape around them; the "e" has a hole.
        assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [1, 2, 1, 1, 1]);
        assert_eq!(found[4][0].nodes.len(), 5);
        let design = crate::art::design::read(data).unwrap();
        assert!(design.lines_only());
        assert!((design.aspect() - 1.0).abs() < 0.1);
    }
}
