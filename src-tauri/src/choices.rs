//! Everything a person can choose about an engraving, and what those choices come to.
//!
//! [`Appearance`] is how the picture looks. [`Advanced`] is how the engraver is driven,
//! where every setting left alone means "recommended". [`Resolved`] is what the
//! advanced settings came to for one material, with every value inside its limits; it
//! is what the engraving is built from and what a saved project remembers.

use serde::{Deserialize, Serialize};

use crate::art::dither::Shading;
use crate::job::raster::{self, Sweep, DOT_MM};

/// How the picture should look. Which fields matter depends on the style; the rest are
/// ignored. Every default leaves the picture as Photon Finish would draw it unasked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    /// Lighter (negative) or darker (positive), -2 to 2. Photo and Sketch.
    pub darkness: f32,
    /// Flatter (negative) or punchier (positive), -2 to 2. Photo.
    pub contrast: f32,
    /// How much counts as black, -2 (little) to 2 (a lot). Bold.
    pub cutoff: f32,
    /// Fewer (negative) or more (positive) lines, -3 to 3. Outline.
    pub lines: f32,
    /// Lines shorter than this are left out as specks, mm. Outline.
    pub speck_mm: f64,
    /// Less (negative) or more (positive) detail in the drawing, -2 to 2. Sketch.
    pub sketch_detail: i32,
    /// Leave everything behind the main subject unburned.
    pub remove_background: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            darkness: 0.0,
            contrast: 0.0,
            cutoff: 0.0,
            lines: 0.0,
            speck_mm: 2.0,
            sketch_detail: 0,
            remove_background: false,
        }
    }
}

impl Appearance {
    /// The same choices with every value brought inside its limits.
    pub fn clamped(self) -> Appearance {
        let finite = |value: f32, low: f32, high: f32| if value.is_finite() { value.clamp(low, high) } else { 0.0 };
        Appearance {
            darkness: finite(self.darkness, -2.0, 2.0),
            contrast: finite(self.contrast, -2.0, 2.0),
            cutoff: finite(self.cutoff, -2.0, 2.0),
            lines: finite(self.lines, -3.0, 3.0),
            speck_mm: if self.speck_mm.is_finite() { self.speck_mm.clamp(0.0, 20.0) } else { 2.0 },
            sketch_detail: self.sketch_detail.clamp(-2, 2),
            remove_background: self.remove_background,
        }
    }

    /// Length of the shorter side the Sketch network is shown, pixels. A smaller
    /// picture gives fewer, bolder lines and a larger one more, finer lines; the middle
    /// is the size the network was trained near.
    pub fn sketch_side(&self) -> f64 {
        [256.0, 384.0, 512.0, 608.0, 704.0][(self.sketch_detail.clamp(-2, 2) + 2) as usize]
    }
}

/// How the engraver is driven. `None` means "use what Photon Finish recommends".
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Advanced {
    /// Head speed, mm/min. Recommended: from the material table.
    pub speed_mm_min: Option<f64>,
    /// Laser power, percent. Recommended: from the material table.
    pub power_percent: Option<f64>,
    /// How many times the whole engraving is done. Recommended: once.
    pub passes: Option<u32>,
    /// Distance between sweeps, mm. Recommended: 0.1.
    pub line_mm: Option<f64>,
    /// Run-up past each end of a sweep, mm. Recommended: sized from the speed.
    pub run_up_mm: Option<f64>,
    /// Burn in both directions. Recommended: yes.
    pub both_ways: Option<bool>,
    /// Which way the head sweeps. Recommended: across.
    pub sweep: Option<Sweep>,
    /// Burn the light parts of the picture instead of the dark. Recommended: no.
    pub invert: Option<bool>,
    /// How shading is made from dots. Recommended: Floyd–Steinberg.
    pub shading: Option<Shading>,
}

/// The advanced settings as actually used, every value within its limits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resolved {
    pub speed_mm_min: f64,
    pub power_percent: f64,
    pub passes: u32,
    pub line_mm: f64,
    /// `None` is "sized from the speed"; the size it comes to is [`raster::Settings::overscan_mm`].
    pub run_up_mm: Option<f64>,
    pub both_ways: bool,
    pub sweep: Sweep,
    pub invert: bool,
    pub shading: Shading,
}

impl Advanced {
    /// What these settings come to for a material that recommends `speed_mm_min` and
    /// `power_percent`.
    pub fn resolve(&self, speed_mm_min: f64, power_percent: f64) -> Resolved {
        Resolved {
            speed_mm_min: self.speed_mm_min.unwrap_or(speed_mm_min),
            power_percent: self.power_percent.unwrap_or(power_percent),
            passes: self.passes.unwrap_or(1),
            line_mm: self.line_mm.unwrap_or(DOT_MM),
            run_up_mm: self.run_up_mm,
            both_ways: self.both_ways.unwrap_or(true),
            sweep: self.sweep.unwrap_or(Sweep::Across),
            invert: self.invert.unwrap_or(false),
            shading: self.shading.unwrap_or_default(),
        }
        .clamped()
    }
}

impl Resolved {
    /// The fewest hand-set settings that give exactly these for a material that
    /// recommends `speed_mm_min` and `power_percent`: only what differs is set.
    pub fn as_changes(&self, speed_mm_min: f64, power_percent: f64) -> Advanced {
        let usual = Advanced::default().resolve(speed_mm_min, power_percent);
        fn changed<T: PartialEq>(now: T, usual: T) -> Option<T> {
            (now != usual).then_some(now)
        }
        Advanced {
            speed_mm_min: changed(self.speed_mm_min, usual.speed_mm_min),
            power_percent: changed(self.power_percent, usual.power_percent),
            passes: changed(self.passes, usual.passes),
            line_mm: changed(self.line_mm, usual.line_mm),
            run_up_mm: self.run_up_mm,
            both_ways: changed(self.both_ways, usual.both_ways),
            sweep: changed(self.sweep, usual.sweep),
            invert: changed(self.invert, usual.invert),
            shading: changed(self.shading, usual.shading),
        }
    }

    /// The same settings with every value brought inside its limits. A value that is
    /// not a number at all falls to the safe end of its range.
    pub fn clamped(self) -> Resolved {
        let within = |value: f64, low: f64, high: f64| if value.is_finite() { value.clamp(low, high) } else { low };
        Resolved {
            speed_mm_min: within(self.speed_mm_min, 100.0, 6000.0),
            power_percent: within(self.power_percent, 1.0, 100.0),
            passes: self.passes.clamp(1, 10),
            line_mm: within(self.line_mm, 0.05, 0.3),
            run_up_mm: self.run_up_mm.map(|mm| within(mm, 0.0, 10.0)),
            ..self
        }
    }

    /// These settings as the engraving code takes them. Power becomes the controller's
    /// S units, never above its full power of 1000.
    pub fn raster(&self) -> raster::Settings {
        let safe = self.clamped();
        raster::Settings {
            speed_mm_min: safe.speed_mm_min,
            power: (safe.power_percent * 10.0).min(1000.0),
            line_mm: safe.line_mm,
            run_up_mm: safe.run_up_mm,
            both_ways: safe.both_ways,
            sweep: safe.sweep,
        }
    }
}

/// The smallest and largest width a picture may be engraved at, mm.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Limits {
    pub smallest_mm: f64,
    pub widest_mm: f64,
}

/// The narrowest engraving Photon Finish will make, mm.
const SMALLEST_MM: f64 = 10.0;

impl Limits {
    /// The widths that fit a bed `bed_mm` (across, front to back), for a picture whose
    /// height is `aspect` times its width. Room is left for the run-up at each end of a
    /// sweep, which is side to side or front to back depending on the sweep.
    pub fn on_bed(bed_mm: (f64, f64), aspect: f64, settings: &raster::Settings) -> Limits {
        let (across, deep) = bed_mm;
        let run_up = 2.0 * settings.overscan_mm();
        let widest = match settings.sweep {
            Sweep::Across => (across - run_up).min(deep / aspect),
            Sweep::UpAndDown => across.min((deep - run_up) / aspect),
        }
        .max(1.0);
        Limits {
            smallest_mm: SMALLEST_MM.min(widest),
            widest_mm: widest,
        }
    }
}

/// Which of the two size boxes was typed in.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Width,
    Height,
}

/// A size for the engraving, and whether what was asked for had to be changed to fit.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Sized {
    pub width_mm: f64,
    pub height_mm: f64,
    /// `Some("big")` or `Some("small")` when the size asked for did not fit.
    pub corrected: Option<&'static str>,
}

/// The size that goes with one typed side, keeping the picture's own proportions.
/// `aspect` is the picture's true height over width, so going back and forth between
/// the two boxes never drifts: the width is always the one number kept.
pub fn size_from(side: Side, typed_mm: f64, aspect: f64, limits: Limits) -> Sized {
    let asked = match side {
        Side::Width => typed_mm,
        Side::Height => typed_mm / aspect,
    };
    let width_mm = asked.clamp(limits.smallest_mm, limits.widest_mm);
    Sized {
        width_mm,
        height_mm: width_mm * aspect,
        // A hair of slack, so a size shown rounded and typed back is not "corrected".
        corrected: if asked > limits.widest_mm + 0.05 {
            Some("big")
        } else if asked < limits.smallest_mm - 0.05 {
            Some("small")
        } else {
            None
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_changed_means_the_material_table_and_todays_pattern() {
        let resolved = Advanced::default().resolve(3000.0, 60.0);
        assert_eq!(resolved.raster(), raster::Settings::recommended(3000.0, 600.0));
        assert_eq!((resolved.passes, resolved.invert, resolved.shading), (1, false, Shading::FloydSteinberg));
    }

    #[test]
    fn values_out_of_range_are_brought_back_inside() {
        let wild = Advanced {
            speed_mm_min: Some(99_999.0),
            power_percent: Some(250.0),
            passes: Some(500),
            line_mm: Some(0.0),
            run_up_mm: Some(-4.0),
            ..Advanced::default()
        }
        .resolve(3000.0, 60.0);
        assert_eq!((wild.speed_mm_min, wild.power_percent, wild.passes), (6000.0, 100.0, 10));
        assert_eq!((wild.line_mm, wild.run_up_mm), (0.05, Some(0.0)));
        assert_eq!(wild.raster().power, 1000.0, "never above full power");

        let low = Advanced { speed_mm_min: Some(1.0), power_percent: Some(0.0), passes: Some(0), line_mm: Some(9.0), run_up_mm: Some(50.0), ..Advanced::default() }
            .resolve(3000.0, 60.0);
        assert_eq!((low.speed_mm_min, low.power_percent, low.passes, low.line_mm, low.run_up_mm), (100.0, 1.0, 1, 0.3, Some(10.0)));

        let nonsense = Resolved { speed_mm_min: f64::NAN, power_percent: f64::INFINITY, ..Advanced::default().resolve(3000.0, 60.0) }.clamped();
        assert_eq!((nonsense.speed_mm_min, nonsense.power_percent), (100.0, 1.0));
    }

    #[test]
    fn a_saved_snapshot_comes_back_as_only_the_settings_that_differ() {
        let saved = Advanced { passes: Some(3), ..Advanced::default() }.resolve(3000.0, 60.0);
        // Same table as when it was saved: only the passes were changed.
        assert_eq!(saved.as_changes(3000.0, 60.0), Advanced { passes: Some(3), ..Advanced::default() });
        // The table has moved on since: the saved speed and power are kept by hand.
        let kept = saved.as_changes(2500.0, 70.0);
        assert_eq!((kept.speed_mm_min, kept.power_percent, kept.passes), (Some(3000.0), Some(60.0), Some(3)));
        assert_eq!(kept.resolve(2500.0, 70.0), saved);
    }

    #[test]
    fn appearance_is_clamped_too() {
        let wild = Appearance { darkness: 9.0, contrast: -9.0, cutoff: f32::NAN, lines: 7.0, speck_mm: -1.0, sketch_detail: 40, remove_background: true }.clamped();
        assert_eq!((wild.darkness, wild.contrast, wild.cutoff, wild.lines), (2.0, -2.0, 0.0, 3.0));
        assert_eq!((wild.speck_mm, wild.sketch_detail), (0.0, 2));
        assert_eq!(Appearance::default().sketch_side(), 512.0);
        assert!(Appearance { sketch_detail: -2, ..Default::default() }.sketch_side() < 512.0);
    }

    fn limits(aspect: f64) -> Limits {
        Limits::on_bed((400.0, 400.0), aspect, &raster::Settings::recommended(3000.0, 600.0))
    }

    #[test]
    fn typing_one_side_gives_the_other_in_proportion() {
        // Wide, tall and square pictures.
        for aspect in [853.0 / 1280.0, 1547.0 / 1280.0, 1.0] {
            let from_width = size_from(Side::Width, 120.0, aspect, limits(aspect));
            assert_eq!(from_width.width_mm, 120.0);
            assert!((from_width.height_mm / from_width.width_mm - aspect).abs() < 1e-12);
            let from_height = size_from(Side::Height, 90.0, aspect, limits(aspect));
            assert!((from_height.height_mm - 90.0).abs() < 1e-9);
            assert!((from_height.height_mm / from_height.width_mm - aspect).abs() < 1e-12);
            assert_eq!((from_width.corrected, from_height.corrected), (None, None));
        }
    }

    #[test]
    fn going_back_and_forth_between_the_boxes_does_not_drift() {
        let aspect = 1547.0 / 1280.0;
        let mut size = size_from(Side::Width, 123.4, aspect, limits(aspect));
        for _ in 0..50 {
            // What the boxes show is rounded to a tenth of a millimetre.
            let shown_height = (size.height_mm * 10.0).round() / 10.0;
            size = size_from(Side::Height, shown_height, aspect, limits(aspect));
            let shown_width = (size.width_mm * 10.0).round() / 10.0;
            size = size_from(Side::Width, shown_width, aspect, limits(aspect));
        }
        assert!((size.width_mm - 123.4).abs() < 0.11, "{}", size.width_mm);
        assert!((size.height_mm / size.width_mm - aspect).abs() < 1e-12);
    }

    #[test]
    fn a_size_that_does_not_fit_is_corrected_to_the_nearest_that_does() {
        for aspect in [0.5, 1.0, 2.0] {
            let limits = limits(aspect);
            for side in [Side::Width, Side::Height] {
                let big = size_from(side, 5000.0, aspect, limits);
                assert_eq!((big.width_mm, big.corrected), (limits.widest_mm, Some("big")));
                assert!(big.width_mm <= 400.0 && big.height_mm <= 400.0 + 1e-9);
                let small = size_from(side, 0.5, aspect, limits);
                assert_eq!((small.width_mm, small.corrected), (limits.smallest_mm, Some("small")));
            }
        }
    }

    #[test]
    fn the_bed_limit_leaves_room_for_the_run_up_whichever_way_it_sweeps() {
        let across = raster::Settings::recommended(6000.0, 600.0);
        let up_and_down = raster::Settings { sweep: Sweep::UpAndDown, ..across };
        let run_up = 2.0 * across.overscan_mm();
        assert_eq!(Limits::on_bed((400.0, 400.0), 1.0, &across).widest_mm, 400.0 - run_up);
        assert_eq!(Limits::on_bed((400.0, 400.0), 1.0, &up_and_down).widest_mm, 400.0 - run_up);
        // A wide picture swept up and down can use the full width of the bed.
        assert_eq!(Limits::on_bed((400.0, 400.0), 0.5, &up_and_down).widest_mm, 400.0);
        assert_eq!(Limits::on_bed((400.0, 400.0), 0.5, &across).widest_mm, 400.0 - run_up);
        // A bed that is not square: a square picture is held by the shorter side.
        assert_eq!(Limits::on_bed((300.0, 200.0), 1.0, &across).widest_mm, 200.0);
        assert_eq!(Limits::on_bed((200.0, 300.0), 1.0, &across).widest_mm, 200.0 - run_up);
    }
}
