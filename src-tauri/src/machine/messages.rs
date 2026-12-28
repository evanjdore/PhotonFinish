//! Grbl's numeric alarm and error codes, said the way a person would say them.
//!
//! Meanings follow the Grbl 1.1 interface documentation. The wording is ours and is
//! written for someone who has never heard of G-code.

/// What an `ALARM:n` means and what to do about it.
pub fn alarm(code: u32) -> String {
    match code {
        1 | 2 => "The engraver tried to move past the edge of its frame, so it stopped. \
                  Move the piece closer to the middle, or make the picture smaller."
            .into(),
        3 => "The engraver was reset while it was moving, so it may have lost track of where \
              the laser head is. Line the picture up again before starting."
            .into(),
        4 | 5 => "The engraver's sensor check failed. Switch the engraver off and on, then try again.".into(),
        6 => "The engraver was reset while it was finding its home corner. Try again.".into(),
        7 => "The engraver's safety door switch was triggered while finding its home corner.".into(),
        8 | 9 => "The engraver could not find its home corner. Check that nothing is blocking \
                  the laser head and that it can slide freely, then try again."
            .into(),
        _ => format!(
            "The engraver stopped itself for safety (alarm {code}). Check that it has not been \
             bumped and that nothing is in the way, then try again."
        ),
    }
}

/// What an `error:n` reply means.
pub fn error(code: u32) -> String {
    match code {
        8 => "The engraver was busy and could not do that yet. Wait a moment and try again.".into(),
        9 => "The engraver is locked for safety. Press \"Get ready\" to unlock it.".into(),
        5 => "This engraver is not set up to find its home corner.".into(),
        15 => "That move would go past the edge of the engraver's frame.".into(),
        _ => format!(
            "The engraver did not understand an instruction (error {code}). \
             Nothing has been damaged. Please try again."
        ),
    }
}

/// Shown when the cable is pulled or the engraver loses power.
pub const DISCONNECTED: &str = "Photon Finish lost contact with the engraver. Check that it is \
     switched on and that the USB cable is plugged in at both ends.";

/// Shown when a port opens but nothing sensible answers.
pub const NO_ANSWER: &str = "Something is plugged in, but it is not answering like the engraver. \
     Check that the engraver is switched on.";

/// Shown when the controller restarts in the middle of a job.
pub const UNEXPECTED_RESTART: &str = "The engraver restarted by itself partway through. This can \
     happen if it was bumped or its power flickered. The picture is not finished.";

#[cfg(test)]
mod tests {
    #[test]
    fn every_message_avoids_jargon() {
        let all: Vec<String> = (0..12).map(super::alarm).chain((0..40).map(super::error)).collect();
        for text in all {
            let lower = text.to_lowercase();
            for word in ["grbl", "g-code", "gcode", "eeprom", "baud", "serial"] {
                assert!(!lower.contains(word), "{text:?} contains {word:?}");
            }
        }
    }
}
