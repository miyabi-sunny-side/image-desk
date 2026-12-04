//! Making the dictionary anew, in the background: each source is fetched into `tags-fetch` in
//! the state directory and checked, the readings' dictionary is unpacked, the sources are read
//! and joined, and the dictionary is written to a part beside its place (`tags.sqlite3.part`),
//! which takes the place of the one in use once it is whole. Until then the one in use stays,
//! whether the fetch is stopped, fails, or the desk ends: the next one starts again from the
//! sources fetched whole.
use serde::Serialize;
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::dictionary::{self, Written};
use super::pins::Pins;
use super::readings::Reader;
use super::sources;
use crate::fetch;

/// The folder of the state directory the sources are fetched into.
pub const WORK: &str = image_desk_paths::in_state::TAG_FETCH;

/// Where a fetch stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// None has run since the desk started.
    #[default]
    Idle,
    Running,
    Done,
    Failed,
    Stopped,
}

/// What a running fetch does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// A source comes: `done` of its `total` bytes.
    Fetching,
    /// The readings' dictionary is unpacked.
    Unpacking,
    /// The sources are read and joined, and the names read.
    Reading,
    /// The dictionary is written: `done` of its `total` rows.
    Writing,
    /// The dictionary takes the place of the one in use.
    Installing,
}

/// Where the last fetch stands, or how it ended.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub state: State,
    pub stage: Option<Stage>,
    /// The source being fetched.
    pub source: Option<&'static str>,
    pub done: u64,
    pub total: u64,
    /// Why it failed.
    pub error: Option<String>,
    /// When it started and ended: Unix time in milliseconds.
    pub started: Option<i64>,
    pub finished: Option<i64>,
}

/// Fetches the sources of `pins` into `work`, telling each step to `tell` (stage, source,
/// done, total). Stops when `stop` is set.
///
/// # Errors
///
/// Tells the source that could not be fetched, or [`fetch::STOPPED`].
pub async fn fetch_all(
    http: &reqwest::Client,
    pins: &Pins,
    work: &Path,
    stop: &AtomicBool,
    tell: &(impl Fn(Stage, Option<&'static str>, u64, u64) + Sync),
) -> Result<(), String> {
    std::fs::create_dir_all(work).map_err(|error| format!("{}: {error}", work.display()))?;
    for (name, pin) in pins.sources.each() {
        tell(Stage::Fetching, Some(name), 0, pin.size);
        let known = fetch::Known {
            url: &pin.url,
            sha256: &pin.sha256,
            size: pin.size,
        };
        fetch::fetch(http, known, &work.join(name), None, stop, |done| {
            tell(Stage::Fetching, Some(name), done, pin.size);
        })
        .await
        .map_err(|error| {
            if error == fetch::STOPPED {
                error
            } else {
                format!("{name}: {error}")
            }
        })?;
    }
    Ok(())
}

/// Makes the dictionary of the sources fetched into `work` at `part`, as `pins` have it.
///
/// # Errors
///
/// Tells the source that could not be read, or why the dictionary could not be written.
pub fn build(
    work: &Path,
    part: &Path,
    pins: &Pins,
    built: i64,
    stop: &AtomicBool,
    tell: &impl Fn(Stage, Option<&'static str>, u64, u64),
) -> Result<Written, String> {
    tell(Stage::Unpacking, None, 0, 0);
    let dictionary = unpack(&work.join("readings"), &work.join("ipadic"))?;
    let reader = Reader::open(&dictionary).map_err(|error| format!("readings: {error}"))?;
    tell(Stage::Reading, None, 0, 0);
    let open = |name: &str| {
        File::open(work.join(name))
            .map(BufReader::new)
            .map_err(|error| format!("{name}: {error}"))
    };
    let listed =
        sources::taxonomy(open("taxonomy")?).map_err(|error| format!("taxonomy: {error}"))?;
    let translated = sources::translations(open("translations")?)
        .map_err(|error| format!("translations: {error}"))?;
    let grouped = sources::groups(open("groups")?, &pins.named())
        .map_err(|error| format!("groups: {error}"))?;
    let entries = sources::merge(listed, &translated, &grouped, pins.limits(), |name| {
        reader.read(name)
    });
    drop((translated, grouped, reader));
    tell(Stage::Writing, None, 0, 0);
    dictionary::write(
        part,
        &entries,
        &pins.version(),
        built,
        stop,
        |done, total| {
            tell(Stage::Writing, None, done, total);
        },
    )
}

/// Unpacks the zip archive at `file` into the folder `into`, made anew, and answers with the
/// folder of the dictionary in it: the one that holds `metadata.json`.
fn unpack(file: &Path, into: &Path) -> Result<PathBuf, String> {
    let failed = |error: &dyn std::fmt::Display| format!("readings: {error}");
    match std::fs::remove_dir_all(into) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(failed(&error)),
        _ => {}
    }
    let archive = File::open(file).map_err(|error| failed(&error))?;
    let mut zip = zip::ZipArchive::new(archive).map_err(|error| failed(&error))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|error| failed(&error))?;
        let Some(path) = entry.enclosed_name() else {
            return Err(failed(&"the archive holds a path outside its folder"));
        };
        let target = into.join(path);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|error| failed(&error))?;
            continue;
        }
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(|error| failed(&error))?;
        }
        let mut out = File::create(&target).map_err(|error| failed(&error))?;
        std::io::copy(&mut entry, &mut out).map_err(|error| failed(&error))?;
    }
    let mut folders = vec![into.to_owned()];
    folders.extend(
        std::fs::read_dir(into)
            .map_err(|error| failed(&error))?
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir()),
    );
    folders
        .into_iter()
        .find(|folder| folder.join("metadata.json").is_file())
        .ok_or_else(|| failed(&"the archive holds no dictionary (metadata.json)"))
}
