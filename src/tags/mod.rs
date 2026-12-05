//! The tag dictionary: Danbooru's tags with their categories, post counts, aliases, Japanese
//! names and readings, fetched from the sources pinned in `tags.yaml` when asked to, and looked
//! up by romaji, kana, kanji or English. The dictionary is a file of its own in the state
//! directory, made anew by each fetch; the user's overrides are kept in the database of the
//! desk, outlast the fetches and win over the dictionary. Having no dictionary is no fault: the
//! user's own words are looked up alone.
pub mod characters;
pub mod dictionary;
pub mod import;
pub mod lookup;
pub mod pins;
pub mod presets;
pub mod readings;
pub mod restricted;
pub mod routes;
pub mod sets;
pub mod sources;
pub mod text;

use rusqlite::Connection;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::jobs::now;
use crate::prompt::{self, Item};
use import::{Progress, Stage, State};
use lookup::{Category, Detail, Installed, Of, Refused, Tag, Values};
use pins::Pins;
use sets::{Given, Set, Suggestion};

/// The dictionary of the desk, and the fetch that makes it anew. Clones share them.
#[derive(Clone)]
pub struct Tags {
    shared: Arc<Shared>,
}

struct Shared {
    /// The database of the desk, with the dictionary attached.
    db: Mutex<Connection>,
    /// The state directory.
    state: PathBuf,
    pins: Pins,
    /// Whether the restricted categories are shown.
    on: bool,
    installed: Mutex<Option<Installed>>,
    progress: Mutex<Progress>,
    /// The running fetch is to stop.
    stop: AtomicBool,
    http: reqwest::Client,
}

impl std::fmt::Debug for Tags {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tags")
            .field("state", &self.shared.state)
            .field("on", &self.shared.on)
            .finish_non_exhaustive()
    }
}

/// A source of the dictionary, as the page is told of it: what it is, where it comes from and
/// under what license.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Source {
    pub name: &'static str,
    #[serde(flatten)]
    pub pin: pins::Pin,
}

/// The dictionary in use, as the page is told of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InUse {
    pub version: String,
    pub built: i64,
    /// How many of its tags are shown.
    pub tags: i64,
}

/// Where the dictionary stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    /// The dictionary in use, if there is one.
    pub installed: Option<InUse>,
    /// The version the pins of this build make.
    pub latest: String,
    /// Whether the dictionary in use is the one pinned.
    pub current: bool,
    pub restricted_categories: bool,
    pub sources: Vec<Source>,
    /// The fetch running, or the last one.
    pub fetch: Progress,
}

impl Tags {
    /// The dictionary in the state directory `state`, attached to `conn`, the database of the
    /// desk, as it is made from `pins`; the restricted categories are shown when `on`.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn new(conn: Connection, state: &Path, pins: Pins, on: bool) -> Result<Self, String> {
        // a part a fetch left as the desk ended is no dictionary
        let _ = std::fs::remove_file(part(state));
        let installed = lookup::attach(&conn, &state.join(dictionary::FILE), on)
            .map_err(|error| format!("the tag dictionary: {error:?}"))?;
        Ok(Self {
            shared: Arc::new(Shared {
                db: Mutex::new(conn),
                state: state.to_owned(),
                pins,
                on,
                installed: Mutex::new(installed),
                progress: Mutex::new(Progress::default()),
                stop: AtomicBool::new(false),
                http: crate::fetch::client()?,
            }),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.shared
            .db
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn progress(&self) -> MutexGuard<'_, Progress> {
        self.shared
            .progress
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Where the dictionary stands.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn status(&self) -> Result<Status, Refused> {
        let installed = self
            .shared
            .installed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let installed = match installed {
            Some(installed) => {
                let tags = self
                    .db()
                    .query_row("SELECT count(*) FROM dict_tags", [], |row| row.get(0))?;
                Some(InUse {
                    version: installed.version,
                    built: installed.built,
                    tags,
                })
            }
            None => None,
        };
        let latest = self.shared.pins.version();
        Ok(Status {
            current: installed
                .as_ref()
                .is_some_and(|installed| installed.version == latest),
            installed,
            latest,
            restricted_categories: self.shared.on,
            sources: self
                .shared
                .pins
                .sources
                .each()
                .into_iter()
                .map(|(name, pin)| Source {
                    name,
                    pin: pin.clone(),
                })
                .collect(),
            fetch: self.progress().clone(),
        })
    }

    /// Starts making the dictionary anew from the sources pinned, in the background.
    ///
    /// # Errors
    ///
    /// [`Refused::Conflict`] while it is being made.
    pub fn fetch(&self) -> Result<Status, Refused> {
        {
            let mut progress = self.progress();
            if progress.state == State::Running {
                return Err(Refused::Conflict(
                    "the dictionary is being fetched".to_owned(),
                ));
            }
            *progress = Progress {
                state: State::Running,
                started: Some(now()),
                ..Progress::default()
            };
        }
        self.shared.stop.store(false, Ordering::Relaxed);
        tokio::spawn(self.clone().make());
        self.status()
    }

    /// Stops the fetch running, if any: the dictionary in use stays.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn cancel(&self) -> Result<Status, Refused> {
        if self.progress().state == State::Running {
            self.shared.stop.store(true, Ordering::Relaxed);
        }
        self.status()
    }

    /// Removes the dictionary in use, and what a fetch left: the user's overrides stay.
    ///
    /// # Errors
    ///
    /// [`Refused::Conflict`] while it is being made, and [`Refused::Failed`] when its file
    /// cannot be removed.
    pub fn remove(&self) -> Result<Status, Refused> {
        if self.progress().state == State::Running {
            return Err(Refused::Conflict(
                "the dictionary is being fetched".to_owned(),
            ));
        }
        let state = &self.shared.state;
        let path = state.join(dictionary::FILE);
        {
            let conn = self.db();
            lookup::detach(&conn)?;
            let removed = match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    Err(Refused::Failed(format!("{}: {error}", path.display())))
                }
                _ => Ok(()),
            };
            let installed = lookup::attach(&conn, &path, self.shared.on)?;
            *self
                .shared
                .installed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = installed;
            removed?;
        }
        let _ = std::fs::remove_dir_all(state.join(import::WORK));
        self.status()
    }

    /// Notes what the running fetch does.
    fn step(&self, stage: Stage, source: Option<&'static str>, done: u64, total: u64) {
        let mut progress = self.progress();
        progress.stage = Some(stage);
        progress.source = source;
        progress.done = done;
        progress.total = total;
    }

    /// Makes the dictionary anew, and notes how it ended.
    async fn make(self) {
        let result = self.made().await;
        if result.is_err() {
            let _ = std::fs::remove_file(part(&self.shared.state));
        }
        let mut progress = self.progress();
        progress.finished = Some(now());
        progress.stage = None;
        progress.source = None;
        match result {
            Ok(written) => {
                tracing::info!(
                    tags = written.tags,
                    hidden = written.hidden,
                    terms = written.terms,
                    "the tag dictionary was made"
                );
                progress.state = State::Done;
            }
            Err(error) if error == crate::fetch::STOPPED => {
                tracing::info!("the fetch of the tag dictionary was stopped");
                progress.state = State::Stopped;
            }
            Err(error) => {
                tracing::warn!(%error, "the tag dictionary could not be made");
                progress.state = State::Failed;
                progress.error = Some(error);
            }
        }
    }

    async fn made(&self) -> Result<dictionary::Written, String> {
        let work = self.shared.state.join(import::WORK);
        let step = |stage, source, done, total| self.step(stage, source, done, total);
        import::fetch_all(
            &self.shared.http,
            &self.shared.pins,
            &work,
            &self.shared.stop,
            &step,
        )
        .await?;
        let in_use = self
            .shared
            .installed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map(|installed| installed.built);
        let built = dictionary::made_at(now(), in_use);
        let tags = self.clone();
        let written = tokio::task::spawn_blocking(move || {
            let step = |stage, source, done, total| tags.step(stage, source, done, total);
            import::build(
                &tags.shared.state.join(import::WORK),
                &part(&tags.shared.state),
                &tags.shared.pins,
                built,
                &tags.shared.stop,
                &step,
            )
        })
        .await
        .map_err(|error| format!("the dictionary could not be made: {error}"))??;
        self.step(Stage::Installing, None, 0, 0);
        self.install()?;
        // what was fetched is in the dictionary now
        let _ = std::fs::remove_dir_all(&work);
        Ok(written)
    }

    /// Puts the dictionary made in the place of the one in use.
    fn install(&self) -> Result<(), String> {
        let path = self.shared.state.join(dictionary::FILE);
        let conn = self.db();
        lookup::detach(&conn).map_err(|error| format!("{error:?}"))?;
        // on Windows a file is replaced only while nothing has it open
        let moved = std::fs::rename(part(&self.shared.state), &path)
            .map_err(|error| format!("{}: {error}", path.display()));
        let installed =
            lookup::attach(&conn, &path, self.shared.on).map_err(|error| format!("{error:?}"))?;
        moved?;
        let made = installed.is_some();
        *self
            .shared
            .installed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = installed;
        if made {
            Ok(())
        } else {
            Err(format!(
                "{}: the dictionary made cannot be read",
                path.display()
            ))
        }
    }

    /// The candidates of what is typed: the prompt sets, the characters (with what to write for
    /// a model of `family`), the `loras` and the tags, as [`sets::merge`] puts them, at most
    /// `limit` tags. See [`lookup::search`], [`sets::search`] and [`characters::search`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn suggest(
        &self,
        typed: &str,
        limit: usize,
        family: Option<image_desk_catalog::Family>,
        loras: Vec<crate::loras::FoundLora>,
    ) -> Result<Vec<Suggestion>, Refused> {
        let conn = self.db();
        let found = sets::search(&conn, typed, sets::MOST)?;
        let people = characters::search(&conn, typed, characters::MOST, family)?;
        let tags = lookup::search(&conn, typed, limit)?;
        Ok(sets::merge(typed, found, people, loras, tags, sets::MOST))
    }

    /// See [`characters::list`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn characters(&self) -> Result<Vec<characters::Character>, Refused> {
        characters::list(&self.db())
    }

    /// See [`characters::get`].
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such character.
    pub fn character(&self, id: i64) -> Result<characters::Character, Refused> {
        characters::get(&self.db(), id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no character {id}")))
    }

    /// See [`characters::create`].
    ///
    /// # Errors
    ///
    /// As [`characters::create`].
    pub fn create_character(
        &self,
        given: &characters::Given,
    ) -> Result<characters::Character, Refused> {
        characters::create(&self.db(), given, now())
    }

    /// Keeps `changes` of character `id`.
    ///
    /// # Errors
    ///
    /// As [`characters::update`].
    pub fn change_character(
        &self,
        id: i64,
        changes: characters::Changes,
    ) -> Result<characters::Character, Refused> {
        let conn = self.db();
        let character = characters::get(&conn, id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no character {id}")))?;
        characters::update(&conn, id, &characters::changed(&character, changes), now())
    }

    /// See [`characters::delete`].
    ///
    /// # Errors
    ///
    /// As [`characters::delete`].
    pub fn delete_character(&self, id: i64) -> Result<(), Refused> {
        characters::delete(&self.db(), id)
    }

    /// See [`sets::list`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn sets(&self, category: Option<sets::Category>) -> Result<Vec<Set>, Refused> {
        sets::list(&self.db(), category)
    }

    /// See [`presets::seed`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn seed_sets(&self) -> Result<presets::Seeded, Refused> {
        presets::seed(&self.db(), now())
    }

    /// See [`sets::create`].
    ///
    /// # Errors
    ///
    /// As [`sets::create`].
    pub fn create_set(&self, given: &Given) -> Result<Set, Refused> {
        sets::create(&self.db(), given, now())
    }

    /// See [`sets::update`].
    ///
    /// # Errors
    ///
    /// As [`sets::update`].
    pub fn update_set(&self, id: i64, given: &Given) -> Result<Set, Refused> {
        sets::update(&self.db(), id, given, now())
    }

    /// See [`sets::delete`].
    ///
    /// # Errors
    ///
    /// As [`sets::delete`].
    pub fn delete_set(&self, id: i64) -> Result<(), Refused> {
        sets::delete(&self.db(), id)
    }

    /// The items of `prompt`, a tag where the dictionary (or the user) names one.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn items(&self, prompt: &str) -> Result<Vec<Item>, Refused> {
        let conn = self.db();
        let mut failed = None;
        let items = prompt::items(prompt::parse(prompt), |written| {
            lookup::resolve(&conn, written).unwrap_or_else(|error| {
                failed.get_or_insert(error);
                None
            })
        });
        failed.map_or(Ok(items), Err)
    }

    /// See [`lookup::categories`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn categories(&self) -> Result<Vec<Category>, Refused> {
        lookup::categories(&self.db(), &self.shared.pins.categories)
    }

    /// See [`lookup::list`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn list(
        &self,
        of: &Of,
        typed: &str,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<Tag>, i64), Refused> {
        lookup::list(&self.db(), of, typed, offset, limit)
    }

    /// See [`lookup::entry`].
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such tag shown.
    pub fn entry(&self, name: &str) -> Result<Detail, Refused> {
        lookup::entry(&self.db(), name)?
            .ok_or_else(|| Refused::NotFound(format!("there is no tag {name}")))
    }

    /// See [`lookup::overrides`].
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn overrides(&self) -> Result<Vec<Detail>, Refused> {
        lookup::overrides(&self.db())
    }

    /// See [`lookup::set_override`].
    ///
    /// # Errors
    ///
    /// As [`lookup::set_override`].
    pub fn set_override(&self, name: &str, values: &Values) -> Result<Detail, Refused> {
        lookup::set_override(&self.db(), name, values, now())
    }

    /// See [`lookup::delete_override`].
    ///
    /// # Errors
    ///
    /// As [`lookup::delete_override`].
    pub fn delete_override(&self, name: &str) -> Result<(), Refused> {
        lookup::delete_override(&self.db(), name)
    }
}

/// Where a dictionary being made is written in the state directory `state`.
fn part(state: &Path) -> PathBuf {
    state.join(format!("{}.part", dictionary::FILE))
}
