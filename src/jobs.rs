//! The jobs of the desk as the routes and the worker share them: the database, the folder the
//! pictures are kept in, what tells the worker that there is something to do, and the
//! revision that tells the page that something changed.
//!
//! A picture is kept as files named by the id of its job in the folder `pictures` of the state
//! directory: every job drawn has a small WebP (`12.webp`), and a finished one its whole PNG
//! (`13.png`) as well. The database keeps no path, so that the state directory can be moved,
//! and the same on every system.
//!
//! The holds of the queue are kept here as well, in the database before they are answered: a
//! desk that starts again holds the queue as it was, and takes out a hold that ran out while it
//! was stopped.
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
use crate::hold::{self, Holds, Minutes, Put, Standing};
use crate::orders::Recipe;
use crate::picture;
use crate::queue::{self, Kind, State};
use crate::store::{self, EditView, FinalView, GachaView, Job, Made, Refused};

/// Age threshold (24 hours in ms) after which unreferenced uploaded `control_images` are swept
/// on startup.
const CONTROL_IMAGE_ORPHAN_AGE_MS: i64 = 24 * 60 * 60 * 1000;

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
    /// Those who hold the queue.
    holds: Mutex<Holds>,
}

/// Why the queue was not held, or a hold not lifted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unheld {
    Refused(hold::Refusal),
    /// The holds could not be kept: nothing was changed.
    Storage(String),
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
    /// How many pictures wait in the inbox.
    pub inbox: usize,
    /// Whether anyone holds the queue: no job is begun while one does.
    pub held: bool,
    /// Who holds it, why and until when, in the order they began to.
    pub holds: Vec<hold::Hold>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Running {
    pub id: i64,
    pub kind: Kind,
}

/// Now, as Unix time in seconds.
fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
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
        let mut holds = store::holds(&conn).map_err(|error| format!("{error:?}"))?;
        let ended = holds.run_out(unix_now());
        for one in &ended {
            tracing::info!(by = %one.by, "a hold ran out while the desk was stopped");
        }
        if !ended.is_empty() {
            store::keep_holds(&conn, &holds).map_err(|error| format!("{error:?}"))?;
        }
        if holds.held() {
            let by: Vec<&str> = holds.all().iter().map(|one| one.by.as_str()).collect();
            tracing::info!(?by, "the queue is held");
        }
        // a page that read the jobs before a restart reads them again
        let (revision, _) = watch::channel(now().cast_unsigned());
        let jobs = Self {
            shared: Arc::new(Shared {
                db: Mutex::new(conn),
                pictures: pictures.to_owned(),
                instance,
                revision,
                wake: Notify::new(),
                comfyui_error: Mutex::new(None),
                closing: AtomicBool::new(false),
                holds: Mutex::new(holds),
            }),
        };
        let cutoff = now().saturating_sub(CONTROL_IMAGE_ORPHAN_AGE_MS);
        match jobs.gc_control_images(Some(cutoff)) {
            Ok(pruned) if !pruned.is_empty() => {
                tracing::info!(
                    count = pruned.len(),
                    "pruned stale unreferenced control images"
                );
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(?error, "stale control images could not be pruned");
            }
        }
        Ok(jobs)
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

    /// The file of picture `id` of the inbox of `size`: in the folder `inbox` beside the
    /// pictures.
    fn inbox_path(&self, id: i64, size: Size) -> PathBuf {
        self.shared
            .pictures
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(image_desk_paths::in_state::INBOX)
            .join(file_name(id, size))
    }

    /// The file of control image `id`: `<state>/control-images/{id}.png`.
    fn control_image_path(&self, id: i64) -> PathBuf {
        self.shared
            .pictures
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(image_desk_paths::in_state::CONTROL_IMAGES)
            .join(format!("{id}.png"))
    }

    /// Directory holding artifacts of turnaround `id`: `<state>/turnarounds/{id}`.
    #[must_use]
    pub fn turnaround_dir(&self, id: i64) -> PathBuf {
        self.shared
            .pictures
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(image_desk_paths::in_state::TURNAROUNDS)
            .join(id.to_string())
    }

    /// Directory holding artifacts of 3D model `id`: `<state>/models3d/{id}`.
    #[must_use]
    pub fn model3d_dir(&self, id: i64) -> PathBuf {
        self.shared
            .pictures
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(image_desk_paths::in_state::MODELS_3D)
            .join(id.to_string())
    }

    /// Stores a `ControlNet` guidance image (normalized PNG without thumbnail, deduplicated by
    /// SHA-256).
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when writing to disk or the database fails.
    pub fn add_control_image(
        &self,
        kept: &picture::Normalized,
    ) -> Result<store::ControlImage, Refused> {
        use sha2::Digest as _;
        let sha256 = crate::fetch::hex(&sha2::Sha256::digest(&kept.png));
        let db = self.db();
        let (image, created) = store::add_control_image(&db, &sha256, kept.size, now())?;
        let path = self.control_image_path(image.id);
        if created || !path.exists() {
            write(&path, &kept.png)
                .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))?;
        }
        Ok(image)
    }

    /// Removes PNG files on disk for deleted `control_images` IDs.
    fn remove_control_image_files(&self, ids: &[i64]) {
        for &id in ids {
            let path = self.control_image_path(id);
            if let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(path = %path.display(), %error, "a pruned control image file stayed");
            }
        }
    }

    /// Deletes an unreferenced control image `id` from the database and disk.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when missing, [`Refused::Conflict`] when still referenced by an order
    /// or pose, or [`Refused::Failed`] when the database fails.
    pub fn delete_control_image(&self, id: i64) -> Result<(), Refused> {
        store::delete_control_image(&self.db(), id)?;
        self.remove_control_image_files(&[id]);
        Ok(())
    }

    /// Prunes unreferenced `control_images` (neither referenced by any order nor any saved pose),
    /// optionally restricting to entries created before `older_than` (Unix ms), and removes their
    /// PNG files from disk.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when the database fails.
    pub fn gc_control_images(&self, older_than: Option<i64>) -> Result<Vec<i64>, Refused> {
        let pruned = store::prune_control_images(&self.db(), None, older_than)?;
        self.remove_control_image_files(&pruned);
        Ok(pruned)
    }

    /// Reads the PNG bytes of control image `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when it does not exist, or [`Refused::Failed`] when reading fails.
    pub fn control_image(&self, id: i64) -> Result<Vec<u8>, Refused> {
        if store::control_image(&self.db(), id)?.is_none() {
            return Err(Refused::NotFound(format!("there is no control image {id}")));
        }
        let path = self.control_image_path(id);
        std::fs::read(&path)
            .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))
    }

    /// Whether an open job still references control image `image_id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when the database fails.
    pub fn control_image_still_used(&self, image_id: i64) -> Result<bool, Refused> {
        store::control_image_needed(&self.db(), image_id)
    }

    /// Lists saved 3D poses matching `query`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when the database fails.
    pub fn list_poses(&self, query: &str) -> Result<Vec<crate::poses::Pose>, Refused> {
        crate::poses::list(&self.db(), query)
    }

    /// Gets saved 3D pose `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when the database fails.
    pub fn pose(&self, id: i64) -> Result<Option<crate::poses::Pose>, Refused> {
        crate::poses::get(&self.db(), id)
    }

    /// Creates a new saved 3D pose.
    ///
    /// # Errors
    ///
    /// [`Refused`] on name conflict, missing control image, or database failure.
    pub fn create_pose(
        &self,
        input: &crate::poses::CreatePose,
    ) -> Result<crate::poses::Pose, Refused> {
        crate::poses::create(&self.db(), input, now())
    }

    /// Generates a unique pose name based on `base`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] when the database fails.
    pub fn unique_pose_name(&self, base: &str) -> Result<String, Refused> {
        crate::poses::unique_name(&self.db(), base)
    }

    /// Updates saved 3D pose `id`, pruning any replaced control images no longer referenced.
    ///
    /// # Errors
    ///
    /// [`Refused`] on not found, name conflict, missing control image, or database failure.
    pub fn update_pose(
        &self,
        id: i64,
        patch: &crate::poses::UpdatePose,
    ) -> Result<crate::poses::Pose, Refused> {
        let (pose, pruned) = {
            let db = self.db();
            let before: Vec<i64> = crate::poses::get(&db, id)?
                .map(|p| {
                    [
                        p.openpose_image,
                        p.depth_image,
                        p.normal_image,
                        p.preview_image,
                    ]
                    .into_iter()
                    .flatten()
                    .collect()
                })
                .unwrap_or_default();
            let pose = crate::poses::update(&db, id, patch, now())?;
            let pruned = store::prune_control_images(&db, Some(&before), None)?;
            (pose, pruned)
        };
        self.remove_control_image_files(&pruned);
        Ok(pose)
    }

    /// Deletes saved 3D pose `id`, pruning any control images it alone referenced.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn delete_pose(&self, id: i64) -> Result<(), Refused> {
        let pruned = {
            let db = self.db();
            let before: Vec<i64> = crate::poses::get(&db, id)?
                .map(|p| {
                    [
                        p.openpose_image,
                        p.depth_image,
                        p.normal_image,
                        p.preview_image,
                    ]
                    .into_iter()
                    .flatten()
                    .collect()
                })
                .unwrap_or_default();
            crate::poses::delete(&db, id)?;
            store::prune_control_images(&db, Some(&before), None)?
        };
        self.remove_control_image_files(&pruned);
        Ok(())
    }

    /// Keeps `kept`, a picture handed in with `given` (as [`crate::inbox::checked`] tells it),
    /// in the inbox.
    ///
    /// # Errors
    ///
    /// [`Refused::Conflict`] while the inbox is full, and [`Refused::Failed`] when it could
    /// not be written, or the database failed.
    pub fn receive(
        &self,
        given: &crate::inbox::Given,
        kept: &picture::Imported,
    ) -> Result<crate::inbox::Item, Refused> {
        let item = {
            let db = self.db();
            let id = crate::inbox::add(&db, given, kept.size, now())?;
            let written = [(Size::Whole, &kept.png), (Size::Small, &kept.small)]
                .into_iter()
                .try_for_each(|(size, bytes)| {
                    let path = self.inbox_path(id, size);
                    write(&path, bytes)
                        .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))
                });
            if let Err(error) = written {
                crate::inbox::remove(&db, id)?;
                for size in [Size::Whole, Size::Small] {
                    let _ = std::fs::remove_file(self.inbox_path(id, size));
                }
                return Err(error);
            }
            crate::inbox::get(&db, id)?
                .ok_or_else(|| Refused::Failed("the picture handed in is gone".into()))?
        };
        self.changed();
        Ok(item)
    }

    /// The picture `id` of the inbox, of `size`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when it is not there, and [`Refused::Failed`] when it cannot be
    /// read.
    pub fn inbox_picture(&self, id: i64, size: Size) -> Result<Vec<u8>, Refused> {
        if crate::inbox::get(&self.db(), id)?.is_none() {
            return Err(Refused::NotFound(format!(
                "there is no picture {id} in the inbox"
            )));
        }
        let path = self.inbox_path(id, size);
        std::fs::read(&path)
            .map_err(|error| Refused::Failed(format!("{}: {error}", path.display())))
    }

    /// Takes picture `id` out of the inbox with its files.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when it is not there, and [`Refused::Failed`] when the database
    /// failed.
    pub fn throw_away(&self, id: i64) -> Result<(), Refused> {
        crate::inbox::remove(&self.db(), id)?;
        for size in [Size::Whole, Size::Small] {
            let path = self.inbox_path(id, size);
            if let Err(error) = std::fs::remove_file(&path)
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(path = %path.display(), %error, "a picture of the inbox stayed");
            }
        }
        self.changed();
        Ok(())
    }

    /// Takes picture `id` of the inbox onto the shelf, as a picture brought, and into the album
    /// when `album` or with `labels` on it; it leaves the inbox. Answers it as the shelf tells
    /// it.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when it is not in the inbox or a label is not there, and
    /// [`Refused::Failed`] when it cannot be read or written, or the database failed.
    pub fn take_in(&self, id: i64, album: bool, labels: &[i64]) -> Result<FinalView, Refused> {
        let item = crate::inbox::get(&self.db(), id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no picture {id} in the inbox")))?;
        let known = crate::album::labels(&self.db())?;
        if let Some(label) = labels
            .iter()
            .find(|label| !known.iter().any(|known| known.id == **label))
        {
            return Err(Refused::NotFound(format!(
                "labels: there is no label {label}"
            )));
        }
        let kept = picture::Imported {
            png: self.inbox_picture(id, Size::Whole)?,
            small: self.inbox_picture(id, Size::Small)?,
            size: (item.width, item.height),
        };
        let name = item.name.clone().unwrap_or_else(|| item.sender.clone());
        let view = self.import(&name, &kept)?;
        if album || !labels.is_empty() {
            let db = self.db();
            crate::album::add(&db, view.id, now())?;
            for label in labels {
                crate::album::put_label(&db, view.id, *label, now())?;
            }
        }
        self.throw_away(id)?;
        Ok(view)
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

    /// Has `act` read or write the database.
    ///
    /// # Errors
    ///
    /// What `act` answers.
    pub fn with_db<T>(
        &self,
        act: impl FnOnce(&mut Connection) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        act(&mut self.db())
    }

    /// Has `act` write the database, and tells the page and the worker that something changed
    /// once it did.
    ///
    /// # Errors
    ///
    /// What `act` answers.
    pub fn changing<T>(
        &self,
        act: impl FnOnce(&mut Connection) -> Result<T, Refused>,
    ) -> Result<T, Refused> {
        let done = self.with_db(act)?;
        self.changed();
        Ok(done)
    }

    /// Takes the runs of the flows on whose step has ended (see [`crate::flows::advance`]).
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn advance_runs(&self) -> Result<(), Refused> {
        if self.with_db(|conn| crate::flows::advance(conn, now()))? {
            self.changed();
        }
        Ok(())
    }

    /// Whether a picture uploaded for a job is still to be drawn from: by another job of its
    /// `order` (the mask of an inpaint), or by an edit still to be made of the finished
    /// picture `picture`.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn still_used(&self, order: i64, picture: Option<i64>) -> Result<bool, Refused> {
        let db = self.db();
        Ok(match picture {
            Some(picture) => store::needed(&db, picture)?.is_some(),
            None => store::order_open(&db, order)?,
        })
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
                let kept = kept_by(&db, id)?;
                if !kept.is_empty() {
                    return Err(Refused::Conflict(format!(
                        "picture {id} cannot be deleted while it is {}",
                        kept.join("; and while it is ")
                    )));
                }
            }
            let deleted = store::delete_with_pruned(&mut db, &ids)?;
            let mut failed = Vec::new();
            for (id, _) in deleted.jobs {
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
            self.remove_control_image_files(&deleted.control_images);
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
            inbox: crate::inbox::count(&self.db())?,
            held: self.held(),
            holds: self.holding().all().to_vec(),
        })
    }

    fn holding(&self) -> MutexGuard<'_, Holds> {
        self.shared
            .holds
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Takes out the holds that have run out, and answers whether the queue is held.
    pub fn held(&self) -> bool {
        let (held, ended) = {
            let mut holds = self.holding();
            let ended = holds.run_out(unix_now());
            if !ended.is_empty()
                && let Err(error) = store::keep_holds(&self.db(), &holds)
            {
                tracing::warn!(?error, "the holds could not be kept");
            }
            for one in &ended {
                tracing::info!(by = %one.by, held = holds.held(), "a hold ran out");
            }
            (holds.held(), !ended.is_empty())
        };
        if ended {
            self.shared.revision.send_modify(|revision| *revision += 1);
        }
        held
    }

    /// How long until the first hold runs out: `None` while none does by itself.
    #[must_use]
    pub fn until_a_hold_ends(&self) -> Option<Duration> {
        let end = self.holding().next_end()?;
        Some(Duration::from_secs(end.saturating_sub(unix_now())))
    }

    /// Where the queue stands now, as `/api/hold` tells it.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn standing(&self) -> Result<Standing, Refused> {
        self.held();
        let open = store::open_jobs(&self.db())?;
        Ok(Standing::of(&self.holding(), &open))
    }

    /// Where the queue stands once nothing is drawn, or once `wait` has gone by.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub async fn standing_after(&self, wait: Duration) -> Result<Standing, Refused> {
        let mut revision = self.shared.revision.subscribe();
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let standing = self.standing()?;
            if standing.idle || self.shared.closing.load(Ordering::Relaxed) {
                return Ok(standing);
            }
            tokio::select! {
                changed = revision.changed() => {
                    if changed.is_err() {
                        return Ok(standing);
                    }
                }
                () = tokio::time::sleep_until(deadline) => return self.standing(),
            }
        }
    }

    /// Holds the queue for `by`, for `reason`, as long as `minutes` says: in the place of a
    /// hold of the same name. Kept before it is answered.
    ///
    /// # Errors
    ///
    /// [`Unheld`]: what of it will not do, or that it could not be kept.
    pub fn hold(&self, by: &str, reason: &str, minutes: &Minutes) -> Result<Standing, Unheld> {
        let asked = hold::asked(by, reason, minutes, unix_now()).map_err(Unheld::Refused)?;
        {
            let mut holds = self.holding();
            let before = holds.clone();
            let (by, until) = (asked.by.clone(), asked.until_unix);
            let put = holds.put(asked);
            if let Err(error) = store::keep_holds(&self.db(), &holds) {
                *holds = before;
                return Err(Unheld::Storage(format!("{error:?}")));
            }
            match put {
                Put::New => tracing::info!(by, until_unix = ?until, "the queue is held"),
                Put::Again => tracing::info!(by, until_unix = ?until, "a hold is asked for again"),
            }
        }
        // the worker looks again, and wakes when the hold runs out
        self.changed();
        self.standing()
            .map_err(|error| Unheld::Storage(format!("{error:?}")))
    }

    /// Lifts the hold of `by`, or with `None` every hold; one that is not there is lifted as
    /// well. The queue goes on once no hold is left.
    ///
    /// # Errors
    ///
    /// [`Unheld`]: when `by` names nobody that could hold it, or the holds could not be kept.
    pub fn resume(&self, by: Option<&str>) -> Result<Standing, Unheld> {
        let by = by.map(hold::by).transpose().map_err(Unheld::Refused)?;
        {
            let mut holds = self.holding();
            let before = holds.clone();
            let lifted = holds.lift(by.as_deref());
            if !lifted.is_empty() {
                if let Err(error) = store::keep_holds(&self.db(), &holds) {
                    *holds = before;
                    return Err(Unheld::Storage(format!("{error:?}")));
                }
                for one in &lifted {
                    tracing::info!(by = %one.by, held = holds.held(), "a hold is lifted");
                }
            }
        }
        self.changed();
        self.standing()
            .map_err(|error| Unheld::Storage(format!("{error:?}")))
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

    /// The job to draw next, if any: while the queue is held, the one being drawn alone.
    ///
    /// # Errors
    ///
    /// [`Refused`] when the database failed.
    pub fn next(&self) -> Result<Option<Job>, Refused> {
        let held = self.held();
        let db = self.db();
        match queue::next(&store::open_jobs(&db)?, held) {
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
    pub fn last_holds(&self) -> Result<Option<crate::orders::Holds>, Refused> {
        store::last_holds(&self.db())
    }

    /// Waits until there may be something to do: a job was added or cancelled.
    pub async fn woken(&self) {
        self.shared.wake.notified().await;
    }

    /// Waits `longest`, or less when there may be something to do.
    pub async fn pause(&self, longest: Duration) {
        let _ = tokio::time::timeout(longest, self.woken()).await;
    }

    /// Queues a SAM 3D Body pose extraction job for shelf picture `source_picture`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] if the picture does not exist, or [`Refused::Failed`].
    pub fn create_pose_extraction(
        &self,
        source_picture: i64,
        name: &str,
    ) -> Result<crate::poses::PoseExtraction, Refused> {
        let db = self.db();
        if store::final_view(&db, source_picture)?.is_none() {
            return Err(Refused::NotFound(format!(
                "there is no picture {source_picture}"
            )));
        }
        let job = crate::poses::create_extraction(&db, source_picture, name, now())?;
        drop(db);
        self.changed();
        Ok(job)
    }

    /// Fetches pose extraction job `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn pose_extraction(
        &self,
        id: i64,
    ) -> Result<Option<crate::poses::PoseExtraction>, Refused> {
        crate::poses::get_extraction(&self.db(), id)
    }

    /// Claims the next pending pose extraction job for the worker.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn next_pose_extraction(&self) -> Result<Option<crate::poses::PoseExtraction>, Refused> {
        let claimed = crate::poses::claim_next_extraction(&self.db(), now())?;
        if claimed.is_some() {
            self.changed();
        }
        Ok(claimed)
    }

    /// Marks pose extraction `id` as completed with the created `pose_id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn finish_pose_extraction(&self, id: i64, pose_id: i64) -> Result<(), Refused> {
        crate::poses::finish_extraction(&self.db(), id, pose_id, now())?;
        self.changed();
        Ok(())
    }

    /// Marks pose extraction `id` as failed.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn fail_pose_extraction(&self, id: i64, error: &str) -> Result<(), Refused> {
        crate::poses::fail_extraction(&self.db(), id, error, now())?;
        self.changed();
        Ok(())
    }

    /// Lists all 360-degree turnarounds, newest first.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn list_turnarounds(&self) -> Result<Vec<crate::turnarounds::Turnaround>, Refused> {
        crate::turnarounds::list(&self.db())
    }

    /// Fetches turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn turnaround(&self, id: i64) -> Result<Option<crate::turnarounds::Turnaround>, Refused> {
        crate::turnarounds::get(&self.db(), id)
    }

    /// Queues a new 360-degree turnaround job for shelf picture `source_picture`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] if the picture does not exist, or [`Refused::Failed`].
    pub fn create_turnaround(
        &self,
        source_picture: i64,
        frame_count: u32,
        cutout: bool,
        run_vggt: bool,
    ) -> Result<crate::turnarounds::Turnaround, Refused> {
        self.create_turnaround_with_seed(source_picture, frame_count, cutout, run_vggt, None)
    }

    /// Queues a 360-degree turnaround job with an optional explicit generation seed.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] if the picture does not exist, or [`Refused::Failed`].
    pub fn create_turnaround_with_seed(
        &self,
        source_picture: i64,
        frame_count: u32,
        cutout: bool,
        run_vggt: bool,
        seed: Option<u64>,
    ) -> Result<crate::turnarounds::Turnaround, Refused> {
        let db = self.db();
        if store::final_view(&db, source_picture)?.is_none() {
            return Err(Refused::NotFound(format!(
                "there is no picture {source_picture}"
            )));
        }
        let item = crate::turnarounds::create_with_seed(
            &db,
            source_picture,
            frame_count,
            cutout,
            run_vggt,
            seed,
            now(),
        )?;
        drop(db);
        self.changed();
        Ok(item)
    }

    /// Deletes turnaround `id` from the database and removes its state directory.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn delete_turnaround(&self, id: i64) -> Result<(), Refused> {
        let db = self.db();
        crate::turnarounds::delete(&db, id)?;
        let dir = self.turnaround_dir(id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        drop(db);
        self.changed();
        Ok(())
    }

    /// Cancels turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn cancel_turnaround(&self, id: i64) -> Result<crate::turnarounds::Turnaround, Refused> {
        let item = crate::turnarounds::cancel(&self.db(), id, now())?;
        self.changed();
        Ok(item)
    }

    /// Queues Step 2 (VGGT estimation) for turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn queue_turnaround_vggt(
        &self,
        id: i64,
    ) -> Result<crate::turnarounds::Turnaround, Refused> {
        let item = crate::turnarounds::queue_vggt(&self.db(), id, now())?;
        self.changed();
        Ok(item)
    }

    /// Claims the next turnaround needing Step 1.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn next_turnaround_step1(&self) -> Result<Option<crate::turnarounds::Turnaround>, Refused> {
        let item = crate::turnarounds::claim_next_step1(&self.db(), now())?;
        if item.is_some() {
            self.changed();
        }
        Ok(item)
    }

    /// Completes Step 1 for turnaround `id`, writing frames to `<state>/turnarounds/{id}/frames/`.
    /// Refuses to write files if the record was deleted or cancelled while running.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn finish_turnaround_step1(
        &self,
        id: i64,
        video_mp4: Option<&[u8]>,
        frames: &[Vec<u8>],
    ) -> Result<crate::turnarounds::Turnaround, Refused> {
        let db = self.db();
        let Some(current) = crate::turnarounds::get(&db, id)? else {
            return Err(Refused::NotFound(format!("there is no turnaround {id}")));
        };
        if current.state != "running" {
            return Err(Refused::Conflict(format!(
                "turnaround {id} is no longer running"
            )));
        }
        let dir = self.turnaround_dir(id);
        let video_rel = if let Some(bytes) = video_mp4 {
            let rel = "turnaround.mp4";
            write(&dir.join(rel), bytes).map_err(|e| Refused::Failed(e.to_string()))?;
            Some(rel)
        } else {
            None
        };
        let mut rel_paths = Vec::with_capacity(frames.len());
        for (idx, bytes) in frames.iter().enumerate() {
            let rel = format!("frames/{idx:03}.png");
            write(&dir.join(&rel), bytes).map_err(|e| Refused::Failed(e.to_string()))?;
            rel_paths.push(rel);
        }
        let item = crate::turnarounds::finish_step1(&db, id, video_rel, &rel_paths, now())?;
        drop(db);
        self.changed();
        Ok(item)
    }

    /// Marks Step 1 of turnaround `id` as failed.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn fail_turnaround_step1(&self, id: i64, error: &str) -> Result<(), Refused> {
        crate::turnarounds::fail_step1(&self.db(), id, error, now())?;
        self.changed();
        Ok(())
    }

    /// Claims the next turnaround needing Step 2 (VGGT).
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn next_turnaround_vggt(&self) -> Result<Option<crate::turnarounds::Turnaround>, Refused> {
        let item = crate::turnarounds::claim_next_vggt(&self.db(), now())?;
        if item.is_some() {
            self.changed();
        }
        Ok(item)
    }

    /// Completes Step 2 (VGGT) for turnaround `id`, saving cameras JSON, PLY pointcloud, and
    /// optional depth maps under `<state>/turnarounds/{id}/vggt/`.
    /// Refuses to write files if the record was deleted or cancelled while running.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn finish_turnaround_vggt(
        &self,
        id: i64,
        cameras_json: Option<&[u8]>,
        pointcloud_ply: Option<&[u8]>,
        depth_maps: &[Vec<u8>],
    ) -> Result<crate::turnarounds::Turnaround, Refused> {
        let db = self.db();
        let Some(current) = crate::turnarounds::get(&db, id)? else {
            return Err(Refused::NotFound(format!("there is no turnaround {id}")));
        };
        if current.vggt_state != "running" {
            return Err(Refused::Conflict(format!(
                "turnaround {id} VGGT is no longer running"
            )));
        }
        let dir = self.turnaround_dir(id);
        let cameras_rel = if let Some(bytes) = cameras_json {
            let rel = "vggt/cameras.json";
            write(&dir.join(rel), bytes).map_err(|e| Refused::Failed(e.to_string()))?;
            Some(rel)
        } else {
            None
        };
        let pointcloud_rel = if let Some(bytes) = pointcloud_ply {
            let rel = "vggt/pointcloud.ply";
            write(&dir.join(rel), bytes).map_err(|e| Refused::Failed(e.to_string()))?;
            Some(rel)
        } else {
            None
        };
        for (idx, bytes) in depth_maps.iter().enumerate() {
            let rel = format!("vggt/depth_{idx:03}.png");
            write(&dir.join(rel), bytes).map_err(|e| Refused::Failed(e.to_string()))?;
        }
        let item = crate::turnarounds::finish_vggt(&db, id, cameras_rel, pointcloud_rel, now())?;
        drop(db);
        self.changed();
        Ok(item)
    }

    /// Marks Step 2 (VGGT) of turnaround `id` as failed.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn fail_turnaround_vggt(&self, id: i64, error: &str) -> Result<(), Refused> {
        crate::turnarounds::fail_vggt(&self.db(), id, error, now())?;
        self.changed();
        Ok(())
    }

    /// Reads frame `idx` PNG bytes of turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn turnaround_frame(&self, id: i64, idx: usize) -> Result<Vec<u8>, Refused> {
        let item = self
            .turnaround(id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no turnaround {id}")))?;
        let rel = item
            .frames
            .get(idx)
            .ok_or_else(|| Refused::NotFound(format!("turnaround {id} has no frame {idx}")))?;
        std::fs::read(self.turnaround_dir(id).join(rel)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Refused::NotFound(format!("frame {idx} of turnaround {id} is missing"))
            } else {
                Refused::Failed(e.to_string())
            }
        })
    }

    /// Reads the generated `turnaround.mp4` video bytes of turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn turnaround_video(&self, id: i64) -> Result<Vec<u8>, Refused> {
        let item = self
            .turnaround(id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no turnaround {id}")))?;
        let rel = item
            .video_file
            .as_deref()
            .ok_or_else(|| Refused::NotFound(format!("turnaround {id} has no video file")))?;
        std::fs::read(self.turnaround_dir(id).join(rel)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Refused::NotFound(format!("video of turnaround {id} is missing"))
            } else {
                Refused::Failed(e.to_string())
            }
        })
    }

    /// Reads the VGGT `cameras.json` bytes of turnaround `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn turnaround_vggt_cameras(&self, id: i64) -> Result<Vec<u8>, Refused> {
        let item = self
            .turnaround(id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no turnaround {id}")))?;
        let rel = item
            .vggt_cameras_file
            .as_deref()
            .ok_or_else(|| Refused::NotFound(format!("turnaround {id} has no VGGT cameras yet")))?;
        std::fs::read(self.turnaround_dir(id).join(rel)).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Refused::NotFound(format!("VGGT cameras of turnaround {id} are missing"))
            } else {
                Refused::Failed(e.to_string())
            }
        })
    }

    fn with_model_3d_files(&self, mut item: crate::models3d::Model3d) -> crate::models3d::Model3d {
        item.has_raw = self.model3d_dir(item.id).join("raw.glb").is_file();
        item
    }

    /// Lists 3D models, optionally filtered by `character_id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn list_models_3d(
        &self,
        character_id: Option<i64>,
    ) -> Result<Vec<crate::models3d::Model3d>, Refused> {
        let items = crate::models3d::list(&self.db(), character_id)?;
        Ok(items
            .into_iter()
            .map(|item| self.with_model_3d_files(item))
            .collect())
    }

    /// Fetches 3D model `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn model_3d(&self, id: i64) -> Result<Option<crate::models3d::Model3d>, Refused> {
        Ok(crate::models3d::get(&self.db(), id)?.map(|item| self.with_model_3d_files(item)))
    }

    /// Queues a new 3D model generation job (`meshing` -> `rigging`).
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn create_generated_model_3d(
        &self,
        input: &crate::models3d::NewGenerated<'_>,
    ) -> Result<crate::models3d::Model3d, Refused> {
        let db = self.db();
        if let Some(pic) = input.source_picture
            && store::final_view(&db, pic)?.is_none()
        {
            return Err(Refused::NotFound(format!("there is no picture {pic}")));
        }
        if let Some(ta_id) = input.source_turnaround {
            let Some(ta) = crate::turnarounds::get(&db, ta_id)? else {
                return Err(Refused::NotFound(format!("there is no turnaround {ta_id}")));
            };
            if ta.state != "done" || ta.frames.is_empty() {
                return Err(Refused::Conflict(format!(
                    "turnaround {ta_id} must be done with extracted frames before generating a 3D model"
                )));
            }
            let dir = self.turnaround_dir(ta_id);
            if ta.frames.iter().any(|rel| !dir.join(rel).is_file()) {
                return Err(Refused::Conflict(format!(
                    "turnaround {ta_id} is missing extracted frame files"
                )));
            }
        }
        let item = crate::models3d::create_generated(&db, input, now())?;
        drop(db);
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Imports an external `.glb`, `.fbx`, or `.vrm` file and stores it in `<state>/models3d/{id}/`.
    ///
    /// # Errors
    ///
    /// [`Refused::Conflict`], [`Refused::NotFound`], or [`Refused::Failed`].
    pub fn import_model_3d(
        &self,
        name: &str,
        reading: &str,
        character_id: Option<i64>,
        format: &str,
        rigged: bool,
        bytes: &[u8],
    ) -> Result<crate::models3d::Model3d, Refused> {
        let db = self.db();
        let unique = crate::models3d::unique_name(&db, name)?;
        let item = crate::models3d::create_imported(
            &db,
            &unique,
            reading,
            character_id,
            format,
            rigged,
            now(),
        )?;
        drop(db);
        let dir = self.model3d_dir(item.id);
        let target = if rigged {
            dir.join(format!("rigged.{format}"))
        } else {
            dir.join("raw.glb")
        };
        if let Err(err) = write(&target, bytes) {
            let _ = crate::models3d::delete(&self.db(), item.id);
            return Err(Refused::Failed(err.to_string()));
        }
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Updates 3D model `id` metadata.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn update_model_3d(
        &self,
        id: i64,
        patch: &crate::models3d::UpdateModel3d,
    ) -> Result<crate::models3d::Model3d, Refused> {
        let item = crate::models3d::update(&self.db(), id, patch, now())?;
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Deletes 3D model `id` and removes `<state>/models3d/{id}/`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn delete_model_3d(&self, id: i64) -> Result<(), Refused> {
        let db = self.db();
        crate::models3d::delete(&db, id)?;
        let dir = self.model3d_dir(id);
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        drop(db);
        self.changed();
        Ok(())
    }

    /// Queues Step 2 (re-rigging) for 3D model `id` using its saved `raw.glb`.
    /// Checks DB existence first (returning 404 when absent), refuses active processing states,
    /// and verifies `raw.glb` exists on disk.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`] if active or `raw.glb` is absent, or
    /// [`Refused::Failed`].
    pub fn queue_model_3d_rig(
        &self,
        id: i64,
        rig_backend: &str,
    ) -> Result<crate::models3d::Model3d, Refused> {
        let db = self.db();
        let Some(current) = crate::models3d::get(&db, id)? else {
            return Err(Refused::NotFound(format!("there is no 3D model {id}")));
        };
        if matches!(current.state.as_str(), "waiting" | "meshing" | "rigging") {
            return Err(Refused::Conflict(format!(
                "3D model {id} is currently `{}` and cannot be re-rigged",
                current.state
            )));
        }
        let raw_path = self.model3d_dir(id).join("raw.glb");
        if !raw_path.is_file() {
            return Err(Refused::Conflict(
                "model has no raw.glb mesh to re-rig".into(),
            ));
        }
        let item = crate::models3d::queue_rig(&db, id, rig_backend, now())?;
        drop(db);
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Claims the next 3D model needing Step 1 (mesh generation).
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn next_model_3d_meshing(&self) -> Result<Option<crate::models3d::Model3d>, Refused> {
        let item = crate::models3d::claim_next_meshing(&self.db(), now())?;
        if item.is_some() {
            self.changed();
        }
        Ok(item.map(|item| self.with_model_3d_files(item)))
    }

    /// Saves `raw.glb` (and optional `preview.webp`) and completes Step 1 for 3D model `id`.
    /// Refuses to write files if the record was deleted or left `meshing` state.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn finish_model_3d_meshing(
        &self,
        id: i64,
        raw_glb: &[u8],
        preview_webp: Option<&[u8]>,
    ) -> Result<crate::models3d::Model3d, Refused> {
        let db = self.db();
        let Some(current) = crate::models3d::get(&db, id)? else {
            return Err(Refused::NotFound(format!("there is no 3D model {id}")));
        };
        if current.state != "meshing" {
            return Err(Refused::Conflict(format!(
                "3D model {id} is no longer meshing"
            )));
        }
        let dir = self.model3d_dir(id);
        write(&dir.join("raw.glb"), raw_glb).map_err(|e| Refused::Failed(e.to_string()))?;
        if let Some(preview) = preview_webp {
            let _ = write(&dir.join("preview.webp"), preview);
        }
        let item = crate::models3d::finish_meshing(&db, id, now())?;
        drop(db);
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Claims the next 3D model needing Step 2 (auto-rigging).
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn next_model_3d_rigging(&self) -> Result<Option<crate::models3d::Model3d>, Refused> {
        Ok(crate::models3d::claim_next_rigging(&self.db())?
            .map(|item| self.with_model_3d_files(item)))
    }

    /// Saves `rigged.<format>` and completes Step 2 for 3D model `id`.
    /// Refuses to write files if the record was deleted or left `rigging` state.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
    pub fn finish_model_3d_rigging(
        &self,
        id: i64,
        format: &str,
        bytes: &[u8],
    ) -> Result<crate::models3d::Model3d, Refused> {
        let db = self.db();
        let Some(current) = crate::models3d::get(&db, id)? else {
            return Err(Refused::NotFound(format!("there is no 3D model {id}")));
        };
        if current.state != "rigging" {
            return Err(Refused::Conflict(format!(
                "3D model {id} is no longer rigging"
            )));
        }
        let dir = self.model3d_dir(id);
        write(&dir.join(format!("rigged.{format}")), bytes)
            .map_err(|e| Refused::Failed(e.to_string()))?;
        if current.format != format {
            let _ = std::fs::remove_file(dir.join(format!("rigged.{}", current.format)));
        }
        let item = crate::models3d::finish_rigging(&db, id, format, now())?;
        drop(db);
        self.changed();
        Ok(self.with_model_3d_files(item))
    }

    /// Marks 3D model `id` as failed while keeping `raw.glb` intact.
    ///
    /// # Errors
    ///
    /// [`Refused::Failed`] on database error.
    pub fn fail_model_3d(&self, id: i64, error: &str) -> Result<(), Refused> {
        crate::models3d::fail(&self.db(), id, error, now())?;
        self.changed();
        Ok(())
    }

    /// Reads the 3D model binary (`rigged.<format>` preferred unless `raw` is true).
    /// Returns `(filename, content_type, bytes)`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn model_3d_file(
        &self,
        id: i64,
        raw: bool,
    ) -> Result<(String, &'static str, Vec<u8>), Refused> {
        let item = self
            .model_3d(id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no 3D model {id}")))?;
        let dir = self.model3d_dir(id);
        let (path, ext) = if raw {
            (dir.join("raw.glb"), "glb")
        } else {
            let rigged_path = dir.join(format!("rigged.{}", item.format));
            if rigged_path.exists() {
                (rigged_path, item.format.as_str())
            } else {
                (dir.join("raw.glb"), "glb")
            }
        };
        let bytes = std::fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Refused::NotFound(format!("3D model {id} file is not ready yet"))
            } else {
                Refused::Failed(e.to_string())
            }
        })?;
        let mime = match ext {
            "glb" | "vrm" => "model/gltf-binary",
            _ => "application/octet-stream",
        };
        Ok((format!("model-{id}.{ext}"), mime, bytes))
    }

    /// Reads the `preview.webp` thumbnail of 3D model `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] or [`Refused::Failed`].
    pub fn model_3d_preview(&self, id: i64) -> Result<Vec<u8>, Refused> {
        let path = self.model3d_dir(id).join("preview.webp");
        std::fs::read(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Refused::NotFound(format!("3D model {id} has no preview"))
            } else {
                Refused::Failed(e.to_string())
            }
        })
    }
}

/// What keeps finished picture `picture` on the shelf, each told as what it is, with how to
/// let it go: the album, characters, templates, an edit still to be made, a run still going.
fn kept_by(conn: &Connection, picture: i64) -> Result<Vec<String>, Refused> {
    let mut kept = Vec::new();
    if crate::album::holds(conn, picture)? {
        kept.push("in the album (take it out of the album)".to_owned());
    }
    let characters = store::holders(conn, picture)?;
    if !characters.is_empty() {
        kept.push(format!(
            "a picture of the characters {} (take it off them)",
            characters.join(", ")
        ));
    }
    let templates = crate::templates::holders(conn, picture)?;
    if !templates.is_empty() {
        kept.push(format!(
            "a reference of the templates {} (take it off them)",
            templates.join(", ")
        ));
    }
    if let Some(edit) = store::needed(conn, picture)? {
        kept.push(format!(
            "an input of edit {edit}, which is still being made (wait for it, or cancel it)"
        ));
    }
    for run in crate::flows::holding(conn, picture)? {
        kept.push(format!(
            "a reference of a step of run {run}, which is still going (wait for it, or cancel it)"
        ));
    }
    Ok(kept)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orders::{ControlNetSlot, Prompts};
    use image_desk_catalog::{ControlNetType, Family, Gacha, Settings};

    fn sample_png(rgb: [u8; 3]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 8, 8);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let pixels: Vec<u8> = (0..64).flat_map(|_| rgb).collect();
        writer.write_image_data(&pixels).unwrap();
        writer.finish().unwrap();
        out
    }

    fn sdxl_recipe(image_id: i64) -> Recipe {
        Recipe {
            model: "xl-one".into(),
            family: Some(Family::Sdxl),
            positive: "1girl".into(),
            negative: String::new(),
            sent: Prompts {
                positive: "1girl".into(),
                negative: String::new(),
            },
            loras: Vec::new(),
            settings: Settings {
                width: 1024,
                height: 1024,
                steps: 20,
                cfg: 5.0,
                sampler: "euler".into(),
                scheduler: "normal".into(),
            },
            gacha: Some(Gacha { cut: 0.3 }),
            inputs: Vec::new(),
            strength: None,
            masked: None,
            tool: None,
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: vec![ControlNetSlot {
                controlnet: "sdxl-union".into(),
                mode: ControlNetType::Openpose,
                image_id,
                strength: 0.9,
                start_percent: 0.0,
                end_percent: 0.8,
            }],
        }
    }

    #[test]
    fn control_images_gc_prunes_unreferenced_on_order_and_pose_delete_and_cutoff() {
        let dir = tempfile::tempdir().unwrap();
        let jobs = Jobs::new(crate::db::memory(), &dir.path().join("pictures")).unwrap();

        let img_a = jobs
            .add_control_image(&picture::normalized(&sample_png([255, 0, 0])).unwrap())
            .unwrap();
        let img_b = jobs
            .add_control_image(&picture::normalized(&sample_png([0, 255, 0])).unwrap())
            .unwrap();
        let img_c = jobs
            .add_control_image(&picture::normalized(&sample_png([0, 0, 255])).unwrap())
            .unwrap();

        let path_a = jobs.control_image_path(img_a.id);
        let path_b = jobs.control_image_path(img_b.id);
        let path_c = jobs.control_image_path(img_c.id);
        assert!(path_a.exists() && path_b.exists() && path_c.exists());

        // Reference img_a in a gacha and img_b in a pose; leave img_c unreferenced.
        let gacha = jobs.add_gacha(&sdxl_recipe(img_a.id), &[1]).unwrap();
        let pose = jobs
            .create_pose(&crate::poses::CreatePose {
                name: "Pose A".into(),
                reading: String::new(),
                pose_json: None,
                tags: String::new(),
                openpose_image: Some(img_b.id),
                depth_image: None,
                normal_image: None,
                preview_image: None,
            })
            .unwrap();

        // Deleting referenced images directly returns Conflict.
        assert!(matches!(
            jobs.delete_control_image(img_a.id),
            Err(Refused::Conflict(_))
        ));
        assert!(matches!(
            jobs.delete_control_image(img_b.id),
            Err(Refused::Conflict(_))
        ));

        // Deleting gacha prunes img_a (sole reference) while keeping img_b (pose) and img_c (unrelated fresh upload).
        jobs.delete(Kind::Draft, gacha.id).unwrap();
        assert!(!path_a.exists(), "img_a file removed on order delete");
        assert!(matches!(
            jobs.control_image(img_a.id),
            Err(Refused::NotFound(_))
        ));
        assert!(path_b.exists(), "pose-referenced img_b stays");
        assert!(
            path_c.exists(),
            "unrelated unreferenced img_c not touched by targeted delete"
        );

        // Replacing pose's openpose_image with img_c prunes img_b!
        jobs.update_pose(
            pose.id,
            &crate::poses::UpdatePose {
                name: None,
                reading: None,
                pose_json: None,
                tags: None,
                openpose_image: Some(Some(img_c.id)),
                depth_image: None,
                normal_image: None,
                preview_image: None,
            },
        )
        .unwrap();
        assert!(
            !path_b.exists(),
            "replaced img_b file pruned on pose update"
        );
        assert!(matches!(
            jobs.control_image(img_b.id),
            Err(Refused::NotFound(_))
        ));
        assert!(path_c.exists(), "newly linked img_c kept");

        // Deleting the pose prunes img_c!
        jobs.delete_pose(pose.id).unwrap();
        assert!(!path_c.exists(), "img_c file pruned on pose delete");
        assert!(matches!(
            jobs.control_image(img_c.id),
            Err(Refused::NotFound(_))
        ));

        // Age-based GC sweeps stale unreferenced images while sparing recent ones.
        let stale = jobs
            .add_control_image(&picture::normalized(&sample_png([10, 20, 30])).unwrap())
            .unwrap();
        let fresh = jobs
            .add_control_image(&picture::normalized(&sample_png([40, 50, 60])).unwrap())
            .unwrap();
        jobs.with_db(|conn| {
            conn.execute(
                "UPDATE control_images SET created = 1000 WHERE id = ?1",
                [stale.id],
            )?;
            Ok(())
        })
        .unwrap();
        let pruned = jobs.gc_control_images(Some(now() - 10_000)).unwrap();
        assert_eq!(pruned, vec![stale.id]);
        assert!(!jobs.control_image_path(stale.id).exists());
        assert!(jobs.control_image_path(fresh.id).exists());
        // Direct delete removes unreferenced fresh image.
        jobs.delete_control_image(fresh.id).unwrap();
        assert!(!jobs.control_image_path(fresh.id).exists());
        assert!(matches!(
            jobs.delete_control_image(fresh.id),
            Err(Refused::NotFound(_))
        ));
    }
}
