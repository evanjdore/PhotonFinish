//! Keeping the picture and the laser head on the engraver's bed.
//!
//! The engraver does not stop by itself at the far edges of its frame: there are
//! switches only at the home corner, and the board's own travel limits are switched
//! off. So before anything moves, the move is checked here against the bed the
//! controller worked out when the head last found its home corner.
//!
//! Directions are worded as the person standing at the engraver sees them: +x is to
//! the right and +y is toward the back.

use crate::machine::Bed;

/// How far past the edge still counts as on the bed, to forgive rounding, mm.
const SLACK: f64 = 0.02;

/// Check that a picture reaching `reach_x` either side of the head and `reach_y` in
/// front of and behind it stays on the bed. If not, the error is a sentence saying
/// which way to move the head and roughly how far.
pub fn fit(bed: Bed, head: (f64, f64), reach_x: f64, reach_y: f64) -> Result<(), String> {
    if 2.0 * reach_x > bed.width() + SLACK || 2.0 * reach_y > bed.height() + SLACK {
        return Err("The picture is too big for the engraver at this size. Go back and make it smaller.".into());
    }
    // How far the head has to move along one axis: positive is right or back.
    let shift = |position: f64, reach: f64, min: f64, max: f64| {
        if position - reach < min - SLACK {
            min + reach - position
        } else if position + reach > max + SLACK {
            max - reach - position
        } else {
            0.0
        }
    };
    let across = shift(head.0, reach_x, bed.min_x, bed.max_x);
    let deep = shift(head.1, reach_y, bed.min_y, bed.max_y);

    let mut moves = Vec::new();
    if across != 0.0 {
        moves.push(format!("{} about {}", if across > 0.0 { "right" } else { "left" }, distance(across.abs())));
    }
    if deep != 0.0 {
        moves.push(format!("{} about {}", if deep > 0.0 { "back" } else { "forward" }, distance(deep.abs())));
    }
    if moves.is_empty() {
        return Ok(());
    }
    Err(format!(
        "The picture would go past the edge of the engraver's frame. Move the laser head {} and try again.",
        moves.join(" and ")
    ))
}

/// Where a move of (`dx`, `dy`) from `from` ends up once it is kept on the bed.
pub fn clamp(bed: Bed, from: (f64, f64), dx: f64, dy: f64) -> (f64, f64) {
    (
        (from.0 + dx).clamp(bed.min_x, bed.max_x),
        (from.1 + dy).clamp(bed.min_y, bed.max_y),
    )
}

/// A distance in everyday units, rounded up so that moving that far is always enough.
fn distance(mm: f64) -> String {
    let cm = (mm / 10.0 * 10.0).ceil() / 10.0;
    let inches = (mm / 25.4 * 10.0).ceil() / 10.0;
    format!("{} cm ({} inches)", trim(cm.max(0.1)), trim(inches.max(0.1)))
}

/// One decimal place, without a trailing ".0".
fn trim(value: f64) -> String {
    let text = format!("{value:.1}");
    text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BED: Bed = Bed {
        min_x: 0.0,
        max_x: 400.0,
        min_y: 0.0,
        max_y: 400.0,
    };

    #[test]
    fn a_picture_in_the_middle_fits() {
        assert_eq!(fit(BED, (200.0, 200.0), 60.0, 40.0), Ok(()));
    }

    #[test]
    fn a_picture_exactly_touching_the_edge_fits() {
        assert_eq!(fit(BED, (60.0, 40.0), 60.0, 40.0), Ok(()));
        assert_eq!(fit(BED, (340.0, 360.0), 60.0, 40.0), Ok(()));
        assert!(fit(BED, (59.9, 40.0), 60.0, 40.0).is_err());
    }

    #[test]
    fn near_each_edge_it_says_which_way_to_move() {
        let advice = |head| fit(BED, head, 60.0, 40.0).unwrap_err();
        assert!(advice((28.0, 200.0)).contains("Move the laser head right about 3.2 cm (1.3 inches) and try again."));
        assert!(advice((390.0, 200.0)).contains("left about 5 cm (2 inches)"));
        assert!(advice((200.0, 10.0)).contains("back about 3 cm (1.2 inches)"));
        assert!(advice((200.0, 395.0)).contains("forward about 3.5 cm (1.4 inches)"));
    }

    #[test]
    fn in_a_corner_it_gives_both_moves() {
        let advice = fit(BED, (0.0, 400.0), 60.0, 40.0).unwrap_err();
        assert!(advice.contains("right about 6 cm (2.4 inches) and forward about 4 cm (1.6 inches)"), "{advice}");
    }

    #[test]
    fn following_the_advice_is_always_enough() {
        // The distance is rounded up, so a head moved exactly that far must fit.
        assert_eq!(fit(BED, (28.0 + 32.0, 200.0), 60.0, 40.0), Ok(()));
        assert!(fit(BED, (59.95, 200.0), 60.0, 40.0).unwrap_err().contains("right about 0.1 cm (0.1 inches)"));
    }

    #[test]
    fn a_picture_bigger_than_the_bed_is_sent_back_to_be_made_smaller() {
        let advice = fit(BED, (200.0, 200.0), 201.0, 40.0).unwrap_err();
        assert!(advice.contains("make it smaller"), "{advice}");
        assert!(fit(BED, (200.0, 200.0), 40.0, 230.0).unwrap_err().contains("make it smaller"));
        // Exactly the size of the bed still fits, dead centre.
        assert_eq!(fit(BED, (200.0, 200.0), 200.0, 200.0), Ok(()));
    }

    #[test]
    fn the_bed_need_not_start_at_zero() {
        // Stock Grbl puts the whole bed in negative numbers.
        let bed = Bed {
            min_x: -400.0,
            max_x: 0.0,
            min_y: -400.0,
            max_y: 0.0,
        };
        assert_eq!(fit(bed, (-200.0, -200.0), 60.0, 40.0), Ok(()));
        assert!(fit(bed, (-390.0, -200.0), 60.0, 40.0).unwrap_err().contains("right about 5 cm"));
        assert!(fit(bed, (-200.0, -5.0), 60.0, 40.0).unwrap_err().contains("forward about 3.5 cm"));
    }

    #[test]
    fn moves_stop_at_the_edge() {
        assert_eq!(clamp(BED, (380.0, 5.0), 50.0, -50.0), (400.0, 0.0));
        assert_eq!(clamp(BED, (100.0, 100.0), 10.0, -10.0), (110.0, 90.0));
    }

    #[test]
    fn the_messages_avoid_jargon() {
        let advice = fit(BED, (0.0, 0.0), 60.0, 40.0).unwrap_err();
        for word in ["mm", "home", "X", "Y", "coordinate", "G-code"] {
            assert!(!advice.contains(word), "{word} in: {advice}");
        }
    }
}
