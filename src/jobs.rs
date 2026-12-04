//! The jobs of the desk as the routes and the worker share them: the database, the folder the
//! pictures are kept in, what tells the worker that there is something to do, and the
//! revision that tells the page that something changed.
//!
//! A picture is kept as files named by the id of its job in the folder `pictures` of the state
//! directory: every job drawn has a small WebP (`12.webp`), and a finished one its whole PNG
//! (`13.png`) as well. The database keeps no path, so that the state directory can be moved,
//! and the same on every system.
use image_desk_catalog::Family;
use rusqlite::Connection;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{Notify, watch};

use crate::history::{self, Entry};
use crate::orders::Recipe;
use crate::picture;
use crate::queue::{self, Kind, State};
use crate::store::{self, EditView, FinalView, GachaView, Job, Made, Refused};

/// The folder of the state directory the pictures are kept in.
pub const PICTURES: &str = image_desk_paths::in_state::PICTURES;

/// The jobs of the desk. Clones share them.
#[derive(Debug, Clone)]
pub struct Jobs {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    db: Mutex<Connection>,
    pictures: PathBuf,
    /// The number of this database among others.
    instance: u64,
    /// Changes whenever a job, or what the worker can tell of `ComfyUI`, changes.
    revision: watch::Sender<u64>,
    /// Wakes the worker: there is a job to draw, or the one it draws may have been cancelled.
    wake: Notify,
    /// Why `ComfyUI` could not be reached the last time it was asked, until it is again.
    comfyui_error: Mutex<Option<String>>,
    /// The desk is stopping: no request waits for a change any more.
    closing: AtomicBool,
}

/// Where the queue stands.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Status {
    /// Changes whenever anything of the jobs changes: a page that saw another one reads them
    /// again.
    pub revision: u64,
    /// The job being drawn, if any.
    pub running: Option<Running>,
    /// How many jobs wait to be drawn.
    pub waiting: usize,
    /// Why `ComfyUI` could not be reached, while it cannot.
    pub comfyui_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Running {
    pub id: i64,
    pub kind: Kind,
}

/// Now, as Unix time in milliseconds.
#[must_use]
pub fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// What of the picture of a job is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// The small WebP every job drawn has: a draft as it is, a finished picture shrunk.
    Small,
    /// The whole PNG, which a finished picture has.
    Whole,
}

/// The name of the file of the picture of job `id` of `size`.
#[must_use]
pub fn file_name(id: i64, size: Size) -> String {
    match size {
        Size::Small => format!("{id}.webp"),
        Size::Whole => format!("{id}.png"),
    }
}

impl Jobs {
    /// The jobs of the database `conn`, whose pictures are kept in the folder `pictures`, made
    /// when the first is.
    ///
    /// # Errors
    ///
    /// Tells why the database cannot be read.
    pub fn new(conn: Connection, pictures: &Path) -> Result<Self, String> {
        let instance = store::instance(&conn).map_err(|error| format!("{error:?}"))?;
        // a page that read the jobs before a restart reads them again
        let (revision, _) = watch::channel(now().cast_unsigned());
        Ok(Self {
            shared: Arc::new(Shared {
                db: Mutex::new(conn),
                pictures: pictures.to_owned(),
                instance,
                revision,
                wake: Notify::new(),
                comfyui_error: Mutex::new(None),
                closing: AtomicBool::new(false),
            }),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        // a panic while the lock was held leaves the database as SQLite left it
        self.shared
            .db
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Tells the page that something changed, and the worker to look again.
    fn changed(&self) {
        self.shared.revision.send_modify(|revision| *revision += 1);
        self.shared.wake.notify_one();
    }

    fn path(&self, id: i64, size: Size) -> PathBuf {
        self.shared.pictures.join(file_name(id, size))
    }

    /// The number of this database among others.
    #[must_use]
    pub fn instance(&self) -> u64 {
        self.shared.instance
    }

    /// Adds a gacha of `recipe` with a candidate for each of `seeds`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn add_gacha(&self, recipe: &Recipe, seeds: &[u64]) -> Result<GachaView, Refused> {
        let view = {
            let mut db = self.db();
            let id = store::add_gacha(&mut db, recipe, seeds, now())?;
            store::gacha(&db, id)?.ok_or_else(|| Refused::Failed("the gacha is gone".into()))?
        };
        self.changed();
        Ok(view)
    }

    /// Asks for the finished picture of candidate `candidate`, and answers with it and whether
    /// it was asked for now: one asked for before is answered while it is still to be drawn
    /// or drawn.
    ///
    /// # Errors
    ///
    /// [`Refused`] when there is no such candidate or it is not drawn.
    pub fn add_final(&self, candidate: i64) -> Result<(FinalView, bool), Refused> {
        let (view, added) = {
            let mut db = self.db();
            let (id, added) = store::add_final(&mut db, candidate, now())?;
            let view = store::final_view(&db, id)?
                .ok_or_else(|| Refused::Failed("the finished picture is gone".into()))?;
            (view, added)
        };
        if added {
            self.changed();
        }
        Ok((view, added))
    }

    /// Gacha `id`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there.
    pub fn gacha(&self, id: i64) -> Result<GachaView, Refused> {
        store::gacha(&self.db(), id)?.ok_or_else(|| Refused::NotFound(format!("no gacha {id}")))
    }

    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn gachas(&self, before: Option<i64>, limit: u32) -> Result<Vec<GachaView>, Refused> {
        store::gachas(&self.db(), before, limit)
    }

    /// Finished picture `id`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there.
    pub fn final_view(&self, id: i64) -> Result<FinalView, Refused> {
        store::final_view(&self.db(), id)?
            .ok_or_else(|| Refused::NotFound(format!("no finished picture {id}")))
    }

    /// The finished pictures before `before` (or all), the last first, at most `limit`, of
    /// `kind` alone when it is given.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn finals(
        &self,
        before: Option<i64>,
        limit: u32,
        kind: Option<Made>,
    ) -> Result<Vec<FinalView>, Refused> {
        store::finals(&self.db(), before, limit, kind)
    }

    /// Adds an edit of `recipe` with a finished picture to make for each of `seeds`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when an input is no finished picture drawn, or the database failed.
    pub fn add_edit(&self, recipe: &Recipe, seeds: &[u64]) -> Result<EditView, Refused> {
        let view = {
            let mut db = self.db();
            let id = store::add_edit(&mut db, recipe, seeds, now())?;
            store::edit_view(&db, id)?.ok_or_else(|| Refused::Failed("the edit is gone".into()))?
        };
        self.changed();
        Ok(view)
    }

    /// Adds an inpaint of `recipe`, drawn where `mask` paints, with a finished picture to make
    /// for each of `seeds`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when its picture is no finished picture drawn, or the database failed.
    pub fn add_inpaint(
        &self,
        recipe: &Recipe,
        mask: &[u8],
        seeds: &[u64],
    ) -> Result<EditView, Refused> {
        let view = {
            let mut db = self.db();
            let id = store::add_inpaint(&mut db, recipe, mask, seeds, now())?;
            store::edit_view(&db, id)?
                .ok_or_else(|| Refused::Failed("the inpaint is gone".into()))?
        };
        self.changed();
        Ok(view)
    }

    /// The mask of inpaint `order`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is no inpaint.
    pub fn mask(&self, order: i64) -> Result<Vec<u8>, Refused> {
        store::mask(&self.db(), order)?
            .ok_or_else(|| Refused::NotFound(format!("edit {order} has no mask")))
    }

    /// Edit `id`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there.
    pub fn edit(&self, id: i64) -> Result<EditView, Refused> {
        store::edit_view(&self.db(), id)?.ok_or_else(|| Refused::NotFound(format!("no edit {id}")))
    }

    /// Keeps `kept`, a picture the user brought named `name`, on the shelf as a finished
    /// picture.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when it could not be written, or the database failed.
    pub fn import(&self, name: &str, kept: &picture::Imported) -> Result<FinalView, Refused> {
        let view = {
            let mut db = self.db();
            let id = store::import(&mut db, name, kept.size, now())?;
            let written = [(Size::Whole, &kept.png), (Size::Small, &kept.small)]
                .into_iter()
                .try_for_each(|(size, bytes)| {
                    let path = self.path(id, size);
                    write(&path, bytes)
                        .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))
                });
            if let Err(error) = written {
                store::delete(&mut db, &[id])?;
                for size in [Size::Whole, Size::Small] {
                    let _ = std::fs::remove_file(self.path(id, size));
                }
                return Err(error);
            }
            store::final_view(&db, id)?
                .ok_or_else(|| Refused::Failed("the picture brought is gone".into()))?
        };
        self.changed();
        Ok(view)
    }

    /// The size of finished picture `id`, read from its PNG, once it is drawn.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there or not drawn, or its file cannot be read.
    pub fn size(&self, id: i64) -> Result<(u32, u32), Refused> {
        match store::kind(&self.db(), id)? {
            Some((Kind::Final, State::Done)) => {}
            Some((Kind::Final, state)) => {
                return Err(Refused::Conflict(format!(
                    "inputs: picture {id} is not drawn: it is {state:?}"
                )));
            }
            _ => {
                return Err(Refused::NotFound(format!(
                    "inputs: there is no finished picture {id}"
                )));
            }
        }
        let path = self.path(id, Size::Whole);
        let mut head = [0; 24];
        std::fs::File::open(&path)
            .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut head))
            .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))?;
        picture::png_size(&head)
            .ok_or_else(|| Refused::Failed(format!("{}: no PNG", path.display())))
    }

    /// The ids of the jobs of gacha `id` or of finished picture `id`.
    fn ids(db: &Connection, kind: Kind, id: i64) -> Result<Vec<i64>, Refused> {
        let ids = match kind {
            Kind::Draft => store::candidates(db, id)?,
            Kind::Final => store::kind(db, id)?
                .filter(|(of, _)| *of == Kind::Final)
                .map(|_| vec![id])
                .unwrap_or_default(),
        };
        if ids.is_empty() {
            return Err(Refused::NotFound(match kind {
                Kind::Draft => format!("no gacha {id}"),
                Kind::Final => format!("no finished picture {id}"),
            }));
        }
        Ok(ids)
    }

    /// Cancels the candidates of gacha `id` (`Kind::Draft`) or finished picture `id`
    /// (`Kind::Final`) that are still to be drawn. The one being drawn is stopped in `ComfyUI`
    /// by the worker.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there.
    pub fn cancel(&self, kind: Kind, id: i64) -> Result<(), Refused> {
        let cancelled = {
            let db = self.db();
            let ids = Self::ids(&db, kind, id)?;
            store::cancel(&db, &ids, now())?
        };
        if !cancelled.is_empty() {
            self.changed();
        }
        Ok(())
    }

    /// Deletes gacha `id` with its candidates (`Kind::Draft`), or finished picture `id`
    /// (`Kind::Final`), with their pictures. What is being drawn of it is stopped by the
    /// worker.
    ///
    /// # Errors
    ///
    /// [`Refused`] when it is not there, an edit still to be made takes it, a character holds
    /// it, or a picture could not be deleted.
    pub fn delete(&self, kind: Kind, id: i64) -> Result<(), Refused> {
        let result = {
            let mut db = self.db();
            let ids = Self::ids(&db, kind, id)?;
            if kind == Kind::Final {
                if let Some(edit) = store::needed(&db, id)? {
                    return Err(Refused::Conflict(format!(
                        "picture {id} is an input of edit {edit}, which is still being made"
                    )));
                }
                let holders = store::holders(&db, id)?;
                if !holders.is_empty() {
                    return Err(Refused::Conflict(format!(
                        "picture {id} is held by the characters {}",
                        holders.join(", ")
                    )));
                }
            }
            let deleted = store::delete(&mut db, &ids)?;
            let mut failed = Vec::new();
            for (id, _) in deleted {
                for size in [Size::Small, Size::Whole] {
                    let path = self.path(id, size);
                    match std::fs::remove_file(&path) {
                        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                            failed.push(format!("{}: {error}", path.display()));
                        }
                        _ => {}
                    }
                }
            }
            if failed.is_empty() {
                Ok(())
            } else {
                Err(Refused::Failed(failed.join("; ")))
            }
        };
        self.changed();
        result
    }

    /// The picture of `size` of job `id`, which draws `kind`, once it is drawn. A finished
    /// picture drawn before it was kept small as well is made small when it is first asked
    /// for so.
    ///
    /// # Errors
    ///
    /// [`Refused`] when there is no such job of `kind`, it is not drawn, a draft is asked for
    /// whole, or its file cannot be read.
    pub fn picture(&self, kind: Kind, id: i64, size: Size) -> Result<Vec<u8>, Refused> {
        let found = store::kind(&self.db(), id)?;
        match found {
            Some((of, State::Done)) if of == kind => {}
            Some((of, state)) if of == kind => {
                return Err(Refused::NotFound(format!(
                    "the picture of {id} is not drawn: it is {state:?}"
                )));
            }
            _ => return Err(Refused::NotFound(format!("no picture {id}"))),
        }
        if kind == Kind::Draft && size == Size::Whole {
            return Err(Refused::NotFound(format!("a draft is kept small: {id}")));
        }
        let path = self.path(id, size);
        let read = |path: &Path| {
            std::fs::read(path)
                .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))
        };
        match std::fs::read(&path) {
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound
                    && kind == Kind::Final
                    && size == Size::Small =>
            {
                let small =
                    picture::small(&read(&self.path(id, Size::Whole))?).map_err(Refused::Failed)?;
                write(&path, &small)
                    .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))?;
                Ok(small)
            }
            Err(error) => Err(Refused::Failed(format!("{}: {error}", path.display()))),
            Ok(bytes) => Ok(bytes),
        }
    }

    /// Where the queue stands.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn status(&self) -> Result<Status, Refused> {
        // the revision first: a change after it is told by the next one
        let revision = *self.shared.revision.borrow();
        let open = store::open_jobs(&self.db())?;
        let running = open
            .iter()
            .find(|job| job.state == State::Running)
            .map(|job| Running {
                id: job.id,
                kind: job.kind,
            });
        Ok(Status {
            revision,
            running,
            waiting: open
                .iter()
                .filter(|job| job.state == State::Waiting)
                .count(),
            comfyui_error: self.comfyui_error(),
        })
    }

    /// Waits until the revision is other than `seen`, at most `longest`, and not at all once
    /// the desk is stopping.
    pub async fn changed_from(&self, seen: u64, longest: Duration) {
        let mut revision = self.shared.revision.subscribe();
        let changed =
            revision.wait_for(|now| *now != seen || self.shared.closing.load(Ordering::Relaxed));
        let _ = tokio::time::timeout(longest, changed).await;
    }

    /// Ends the waits for a change: the desk is stopping, and waits for the requests it is
    /// answering.
    pub fn close(&self) {
        self.shared.closing.store(true, Ordering::Relaxed);
        self.shared.revision.send_modify(|revision| *revision += 1);
    }

    fn comfyui_error(&self) -> Option<String> {
        self.shared
            .comfyui_error
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Notes why `ComfyUI` could not be reached, or that it can (`None`).
    pub fn set_comfyui_error(&self, error: Option<String>) {
        let changed = {
            let mut told = self
                .shared
                .comfyui_error
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let changed = *told != error;
            *told = error;
            changed
        };
        if changed {
            self.shared.revision.send_modify(|revision| *revision += 1);
        }
    }

    /// The job to draw next, if any.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn next(&self) -> Result<Option<Job>, Refused> {
        let db = self.db();
        match queue::next(&store::open_jobs(&db)?) {
            Some(id) => store::job(&db, id),
            None => Ok(None),
        }
    }

    /// Has job `id` be drawn, if it is still to be: answers whether it is.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn start(&self, id: i64) -> Result<bool, Refused> {
        let started = store::start(&self.db(), id, now())?;
        if started {
            self.shared.revision.send_modify(|revision| *revision += 1);
        }
        Ok(started)
    }

    /// Whether job `id` is still being drawn: neither cancelled nor deleted.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn running(&self, id: i64) -> Result<bool, Refused> {
        Ok(matches!(
            store::kind(&self.db(), id)?,
            Some((_, State::Running))
        ))
    }

    /// Keeps `small` as the small picture of job `id`, and `whole` as its whole one when it
    /// draws a finished picture, and has the job drawn, if it is still being drawn: answers
    /// whether it was.
    ///
    /// # Errors
    ///
    /// [`Refused`] when a picture could not be written, or the database failed.
    pub fn drawn(&self, id: i64, small: &[u8], whole: Option<&[u8]>) -> Result<bool, Refused> {
        let kept = {
            let db = self.db();
            if !matches!(store::kind(&db, id)?, Some((_, State::Running))) {
                return Ok(false);
            }
            let pictures = [(Size::Whole, whole), (Size::Small, Some(small))];
            for (size, bytes) in pictures {
                if let Some(bytes) = bytes {
                    let path = self.path(id, size);
                    write(&path, bytes)
                        .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))?;
                }
            }
            store::finish(&db, id, Ok(()), now())?
        };
        self.changed();
        Ok(kept)
    }

    /// Has job `id` fail for `why`, if it is still being drawn.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn failed(&self, id: i64, why: String) -> Result<(), Refused> {
        store::finish(&self.db(), id, Err(why), now())?;
        self.changed();
        Ok(())
    }

    /// See [`history::search`].
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn history(
        &self,
        query: &str,
        kind: Option<Made>,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<Entry>, Refused> {
        Ok(history::search(&self.db(), query, kind, offset, limit)?)
    }

    /// Removes entry `id` of the history.
    ///
    /// # Errors
    ///
    /// [`Refused`] when there is no such entry.
    pub fn delete_history(&self, id: i64) -> Result<(), Refused> {
        if history::delete(&self.db(), id)? {
            Ok(())
        } else {
            Err(Refused::NotFound(format!(
                "there is no entry {id} of the history"
            )))
        }
    }

    /// The family of the model of the job last given to `ComfyUI`, if any was.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn last_family(&self) -> Result<Option<Family>, Refused> {
        store::last_family(&self.db())
    }

    /// Waits until there may be something to do: a job was added or cancelled.
    pub async fn woken(&self) {
        self.shared.wake.notified().await;
    }

    /// Waits `longest`, or less when there may be something to do.
    pub async fn pause(&self, longest: Duration) {
        let _ = tokio::time::timeout(longest, self.woken()).await;
    }
}

/// Writes `bytes` to the file at `path` whole or not at all: to a file beside it first, which
/// then takes its place.
fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}
