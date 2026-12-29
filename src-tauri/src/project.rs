//! Saved projects: one `.photon` file holding a picture and every choice made about it,
//! so an engraving can be picked up again later or repeated exactly.
//!
//! The file is a ZIP archive:
//!
//! - `manifest.json`: the choices, as [`Manifest`]
//! - `images/0.<ext>`: the picture exactly as it was opened, byte for byte
//! - `background.jpg`: the person's own photo of their piece, if they gave one
//! - `thumbnail.png`: a small picture of the engraving, for file browsers
//!
//! Lengths are millimetres and speeds millimetres per minute. Nothing about the
//! engraver itself is kept (connection, practice mode, where the head is, the home
//! spot), nor the safety ticks, nor the engraver's instructions, which are worked out
//! afresh from the choices every time.

use std::io::{Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::art::Style;
use crate::choices::{Advanced, Appearance, Resolved};
use crate::materials::Module;

/// The version of the file layout this copy of PhotonFinish writes and can read.
pub const FORMAT_VERSION: u32 = 1;

const MANIFEST: &str = "manifest.json";
const BACKGROUND: &str = "background.jpg";
const THUMBNAIL: &str = "thumbnail.png";

const DAMAGED: &str = "This file is damaged, or it is not a PhotonFinish project.";
const NEWER: &str = "This project was saved by a newer version of PhotonFinish. Update PhotonFinish to open it.";
const NO_PICTURE: &str = "This project's picture is missing from the file, so it cannot be opened.";
const NOT_SAVED: &str = "PhotonFinish could not save the project there. Try another folder.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format_version: u32,
    /// The version of PhotonFinish that saved the file.
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub name: String,
    /// When the project was first and last saved, as UTC date and time.
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub modified: String,
    pub picture: PictureEntry,
    pub choices: Choices,
    /// Settings changed by hand, or `None` when everything is as recommended.
    #[serde(default)]
    pub advanced: Option<Advanced>,
    /// What the settings came to when the project was saved. Used on opening, so the
    /// engraving repeats even if a later PhotonFinish recommends something else.
    #[serde(default)]
    pub resolved: Option<Resolved>,
    #[serde(default)]
    pub result: Option<Outcome>,
    /// Each time the project has been engraved.
    #[serde(default)]
    pub history: Vec<Burned>,
    #[serde(default)]
    pub note: String,
    /// Anything a later version added that this one does not know, kept as found.
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureEntry {
    /// Where the picture is inside the archive.
    pub file: String,
    /// What the picture's file was called when it was opened.
    #[serde(default)]
    pub original_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    pub style: Style,
    pub width_mm: f64,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub module: Option<Module>,
    #[serde(default)]
    pub appearance: Appearance,
    /// The piece being engraved, when the person described it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub piece: Option<Piece>,
}

/// The shape and size of the piece being engraved.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub shape: crate::job::PieceShape,
    pub width_mm: f64,
    pub height_mm: f64,
}

impl Piece {
    /// Sizes a piece can sensibly have, millimetres.
    pub const RANGE: std::ops::RangeInclusive<f64> = 5.0..=2000.0;

    pub fn sensible(&self) -> bool {
        Self::RANGE.contains(&self.width_mm) && Self::RANGE.contains(&self.height_mm)
    }
}

/// The engraving the choices came to when the project was saved.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub width_mm: f64,
    pub height_mm: f64,
    pub minutes: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Burned {
    pub when: String,
    #[serde(default)]
    pub minutes: f64,
    /// Whether it ran to the end rather than being stopped.
    #[serde(default)]
    pub finished: bool,
}

/// Everything in a project file.
#[derive(Clone, Debug, PartialEq)]
pub struct Contents {
    pub manifest: Manifest,
    pub picture: Vec<u8>,
    pub background: Option<Vec<u8>>,
    pub thumbnail: Option<Vec<u8>>,
}

/// Where a picture called `name` is kept inside the archive: `images/0.<ext>`.
pub fn picture_entry(name: &str) -> String {
    let extension: String = Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    if extension.is_empty() { "images/0".into() } else { format!("images/0.{extension}") }
}

/// Write a project to `path`. It is written beside `path` under another name first and
/// moved into place only when complete, so a failure never leaves half a file where a
/// good one was.
pub fn write(path: &Path, contents: &Contents) -> Result<(), String> {
    let mut partial = path.as_os_str().to_owned();
    partial.push(".part");
    let partial = Path::new(&partial);
    let outcome = write_archive(partial, contents).and_then(|()| std::fs::rename(partial, path).map_err(|_| ()));
    if outcome.is_err() {
        let _ = std::fs::remove_file(partial);
    }
    outcome.map_err(|()| NOT_SAVED.to_string())
}

fn write_archive(path: &Path, contents: &Contents) -> Result<(), ()> {
    use zip::write::SimpleFileOptions;
    let manifest = serde_json::to_vec_pretty(&contents.manifest).map_err(|_| ())?;
    let mut archive = zip::ZipWriter::new(std::fs::File::create(path).map_err(|_| ())?);
    let packed = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    // Pictures are compressed already.
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut add = |name: &str, bytes: &[u8], options| {
        archive.start_file(name, options).map_err(|_| ())?;
        archive.write_all(bytes).map_err(|_| ())
    };
    add(MANIFEST, &manifest, packed)?;
    add(&contents.manifest.picture.file, &contents.picture, stored)?;
    if let Some(background) = &contents.background {
        add(BACKGROUND, background, stored)?;
    }
    if let Some(thumbnail) = &contents.thumbnail {
        add(THUMBNAIL, thumbnail, stored)?;
    }
    let file = archive.finish().map_err(|_| ())?;
    file.sync_all().map_err(|_| ())
}

/// Read a project from `path`, with a plain sentence for anything that is wrong with it.
pub fn read(path: &Path) -> Result<Contents, String> {
    let file = std::fs::File::open(path).map_err(|_| "PhotonFinish could not open that file.".to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| DAMAGED.to_string())?;
    let mut entry = |name: &str| -> Option<Result<Vec<u8>, String>> {
        let mut file = archive.by_name(name).ok()?;
        let mut bytes = Vec::new();
        Some(file.read_to_end(&mut bytes).map(|_| bytes).map_err(|_| DAMAGED.to_string()))
    };
    let manifest = entry(MANIFEST).ok_or(DAMAGED)??;
    let loose: serde_json::Value = serde_json::from_slice(&manifest).map_err(|_| DAMAGED.to_string())?;
    // Ask about the version before anything else: a newer layout may not fit at all.
    match loose.get("formatVersion").and_then(serde_json::Value::as_u64) {
        Some(version) if version > FORMAT_VERSION as u64 => return Err(NEWER.into()),
        Some(_) => {}
        None => return Err(DAMAGED.into()),
    }
    let manifest: Manifest = serde_json::from_value(loose).map_err(|_| DAMAGED.to_string())?;
    let picture = entry(&manifest.picture.file).ok_or(NO_PICTURE)??;
    Ok(Contents {
        picture,
        background: entry(BACKGROUND).transpose()?,
        thumbnail: entry(THUMBNAIL).transpose()?,
        manifest,
    })
}

/// The date and time now, in UTC, written like `2026-12-28T14:03:07Z`.
pub fn now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    timestamp(seconds)
}

/// Seconds since 1970 as a UTC date and time (the calendar arithmetic is Howard
/// Hinnant's "days from civil", run backwards).
fn timestamp(seconds: u64) -> String {
    let (days, rest) = ((seconds / 86_400) as i64, seconds % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::dither::Shading;
    use crate::job::raster::Sweep;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("photon-finish-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn sample() -> Contents {
        let advanced = Advanced {
            passes: Some(2),
            sweep: Some(Sweep::UpAndDown),
            shading: Some(Shading::Atkinson),
            ..Advanced::default()
        };
        Contents {
            manifest: Manifest {
                format_version: FORMAT_VERSION,
                app_version: "0.1.0".into(),
                name: "Pigeon for Grandma".into(),
                created: timestamp(1_800_000_000),
                modified: timestamp(1_800_000_600),
                picture: PictureEntry { file: picture_entry("Pigeon.JPG"), original_name: "Pigeon.JPG".into() },
                choices: Choices {
                    style: Style::Sketch,
                    width_mm: 123.4,
                    material: Some("wood".into()),
                    module: Some(Module::FiveWatt),
                    appearance: Appearance { darkness: 0.6, sketch_detail: -1, remove_background: true, ..Appearance::default() },
                    piece: Some(Piece { shape: crate::job::PieceShape::Circle, width_mm: 76.2, height_mm: 76.2 }),
                },
                advanced: Some(advanced),
                resolved: Some(advanced.resolve(3000.0, 60.0)),
                result: Some(Outcome { width_mm: 123.4, height_mm: 82.2, minutes: 41.5 }),
                history: vec![Burned { when: timestamp(1_800_000_900), minutes: 40.0, finished: true }],
                note: "Second try, a little lighter.".into(),
                other: serde_json::Map::new(),
            },
            // Not a real picture: any bytes must come back untouched.
            picture: (0..=255u8).cycle().take(70_001).collect(),
            background: Some(vec![9, 8, 7, 6]),
            thumbnail: Some(vec![1, 2, 3]),
        }
    }

    #[test]
    fn a_saved_project_opens_with_everything_as_it_was() {
        let path = folder("round-trip").join("pigeon.photon");
        let saved = sample();
        write(&path, &saved).unwrap();
        let opened = read(&path).unwrap();
        assert_eq!(opened, saved);
        assert_eq!(opened.picture, saved.picture, "the picture's bytes are unchanged");
        assert_eq!(opened.manifest.picture.file, "images/0.jpg");
        assert!(!path.with_extension("photon.part").exists());
        // Saving over it again works and leaves one good file.
        write(&path, &saved).unwrap();
        assert_eq!(read(&path).unwrap(), saved);
    }

    #[test]
    fn the_same_choices_give_the_same_engraving_after_saving_and_opening() {
        use crate::art::{dither, picture::Picture};
        use crate::job::raster;
        let path = folder("same-engraving").join("job.photon");
        let saved = sample();
        write(&path, &saved).unwrap();
        let opened = read(&path).unwrap();
        let engrave = |contents: &Contents| {
            let resolved = contents.manifest.resolved.unwrap();
            let luma = contents.picture.iter().take(60 * 40).map(|&b| b as f32 / 255.0).collect();
            let dots = dither::dots(&Picture { width: 60, height: 40, luma }, Style::Photo, resolved.shading);
            raster::engrave(&dots, resolved.raster()).repeated(resolved.passes).lines
        };
        assert_eq!(engrave(&opened), engrave(&saved));
    }

    /// Write an archive by hand, to make files PhotonFinish itself would not.
    fn archive(path: &Path, entries: &[(&str, &[u8])]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, bytes) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn fields_this_version_does_not_know_are_ignored_and_kept() {
        let path = folder("unknown-fields").join("later.photon");
        let mut manifest = serde_json::to_value(sample().manifest).unwrap();
        manifest["engravedBy"] = "Grandpa".into();
        manifest["choices"]["border"] = serde_json::json!({ "widthMm": 2 });
        manifest["advanced"]["airAssist"] = true.into();
        archive(&path, &[(MANIFEST, &serde_json::to_vec(&manifest).unwrap()), ("images/0.jpg", &[1, 2, 3]), ("extra/notes.txt", b"hello")]);
        let opened = read(&path).unwrap();
        assert_eq!(opened.manifest.choices, sample().manifest.choices);
        assert_eq!(opened.manifest.advanced, sample().manifest.advanced);
        assert_eq!(opened.manifest.other["engravedBy"], "Grandpa");
        // A manifest with only the essentials opens too.
        let bare = serde_json::json!({ "formatVersion": 1, "picture": { "file": "images/0.jpg" }, "choices": { "style": "photo", "widthMm": 80 } });
        archive(&path, &[(MANIFEST, &serde_json::to_vec(&bare).unwrap()), ("images/0.jpg", &[1])]);
        let opened = read(&path).unwrap();
        assert_eq!((opened.manifest.advanced, opened.manifest.choices.appearance), (None, Appearance::default()));
    }

    #[test]
    fn a_project_from_a_newer_version_says_so() {
        let path = folder("newer").join("future.photon");
        let manifest = serde_json::json!({ "formatVersion": 2, "layout": "something else entirely" });
        archive(&path, &[(MANIFEST, &serde_json::to_vec(&manifest).unwrap())]);
        assert_eq!(read(&path).unwrap_err(), NEWER);
    }

    #[test]
    fn a_damaged_file_gives_a_readable_message() {
        let folder = folder("damaged");
        let good = folder.join("good.photon");
        write(&good, &sample()).unwrap();
        let bytes = std::fs::read(&good).unwrap();
        let cut_short = folder.join("cut-short.photon");
        std::fs::write(&cut_short, &bytes[..bytes.len() / 2]).unwrap();
        assert_eq!(read(&cut_short).unwrap_err(), DAMAGED);
        let not_a_project = folder.join("letter.photon");
        std::fs::write(&not_a_project, b"Dear Evan, the engraver arrived today.").unwrap();
        assert_eq!(read(&not_a_project).unwrap_err(), DAMAGED);
        let no_manifest = folder.join("no-manifest.photon");
        archive(&no_manifest, &[("images/0.jpg", &[1, 2, 3])]);
        assert_eq!(read(&no_manifest).unwrap_err(), DAMAGED);
    }

    #[test]
    fn a_project_without_its_picture_says_so() {
        let path = folder("no-picture").join("empty.photon");
        let manifest = serde_json::to_vec(&sample().manifest).unwrap();
        archive(&path, &[(MANIFEST, &manifest)]);
        assert_eq!(read(&path).unwrap_err(), NO_PICTURE);
    }

    #[test]
    fn dates_are_written_in_the_usual_way() {
        assert_eq!(timestamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(timestamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(timestamp(1_800_000_000), "2027-01-15T08:00:00Z");
        assert_eq!(picture_entry("holiday photo.final.PNG"), "images/0.png");
        assert_eq!(picture_entry("../../etc/pass wd"), "images/0");
    }
}
