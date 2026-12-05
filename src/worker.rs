//! The worker of the desk: it draws the jobs one after another, each by giving its graph to
//! `ComfyUI` and waiting for its picture, as [`queue`] decides. A job it was drawing when the
//! desk stopped is taken up again first: its picture is taken from `ComfyUI` when it was made
//! meanwhile, and it is given again when `ComfyUI` has none of it.
//!
//! Once a job has ended (its picture kept, or it failed or was cancelled), the worker takes
//! what it left in `ComfyUI` out: its prompt from the history, which a restart no longer needs
//! once the picture is kept, and the pictures uploaded for it that no job still to be drawn
//! takes, written over with a blank picture, as `ComfyUI` has no way to delete one.
use image_desk_catalog::Catalog;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::comfyui::{self, ComfyUi, Installed, Progress};
use crate::graph::{self, Order, Pass};
use crate::jobs::Jobs;
use crate::picture;
use crate::queue::{self, Kind, Run, State, Step};
use crate::store::Job;

/// How long what `ComfyUI` said of the files of a model is trusted.
const KNOWN: Duration = Duration::from_mins(1);
/// How long a picture uploaded is trusted to be among the input of `ComfyUI`, which another
/// may clean.
const UPLOADED: Duration = Duration::from_mins(10);
/// The folder of the input of `ComfyUI` the pictures of the edits are uploaded into, each
/// named by [`upload_name`]: the same picture is one file, however often it is drawn from.
pub const UPLOADS: &str = "image-desk";
/// How long the prompt of a job cancelled while it was drawn is waited for to end before it
/// is taken out of the history all the same.
const ENDING: Duration = Duration::from_mins(5);

/// The name a picture `png` is uploaded by: the SHA-256 of its PNG and the number of the
/// database of the desk (`instance`), so that a desk that writes over what it uploaded never
/// writes over what another desk on the same `ComfyUI` uploaded.
#[must_use]
pub fn upload_name(instance: u64, png: &[u8]) -> String {
    use sha2::Digest as _;
    format!(
        "{}-{instance:016x}.png",
        crate::fetch::hex(&sha2::Sha256::digest(png))
    )
}

/// What the worker works with.
#[derive(Debug, Clone)]
pub struct Worker {
    pub jobs: Jobs,
    pub comfyui: ComfyUi,
    pub catalog: Arc<Catalog>,
    /// Whether the desk has `ComfyUI` let go of its models when the family changes.
    pub manage_models: bool,
}

/// What an uploaded picture in `ComfyUI` came from, so cleanup checks whether it is still used.
#[derive(Debug, Clone, Copy)]
enum UploadSource {
    Input(i64),
    Mask,
    ControlImage(i64),
}

/// What the worker remembers from one job to the next.
#[derive(Default)]
struct Memory {
    /// What the job last given to `ComfyUI` had it hold.
    last: Option<crate::orders::Holds>,
    /// The files `ComfyUI` has of the model last drawn, by its id, and since when.
    files: Option<(String, Instant, Installed)>,
    /// The pictures uploaded, by their names, as `LoadImage` loads them, and when.
    uploaded: std::collections::HashMap<String, (String, Instant)>,
}

impl Worker {
    /// Draws the jobs, as long as the desk runs.
    pub async fn work(self) {
        let mut memory = Memory {
            last: self.jobs.last_holds().unwrap_or_else(|error| {
                tracing::error!(?error, "what was last drawn with could not be read");
                None
            }),
            files: None,
            uploaded: std::collections::HashMap::new(),
        };
        loop {
            // a run of a flow whose step ended goes on, after a restart too
            if let Err(error) = self.jobs.advance_runs() {
                tracing::error!(?error, "the runs of the flows could not be taken on");
            }
            match self.jobs.next() {
                Ok(Some(job)) => self.draw(job, &mut memory).await,
                // nothing to draw, or the queue is held: until there may be, or a hold ends
                Ok(None) => match self.jobs.until_a_hold_ends() {
                    Some(left) => self.jobs.pause(left + Duration::from_secs(1)).await,
                    None => self.jobs.woken().await,
                },
                Err(error) => {
                    tracing::error!(?error, "the next job could not be read");
                    self.jobs.pause(Duration::from_secs(5)).await;
                }
            }
        }
    }

    /// Draws `job` to its end: drawn, failed, or no longer to be drawn.
    async fn draw(&self, job: Job, memory: &mut Memory) {
        let id = job.id;
        let mut run = if job.state == State::Running {
            tracing::info!(job = id, "taking up the job drawn before the restart");
            Run::resumed()
        } else {
            Run::fresh()
        };
        match self.jobs.start(id) {
            Ok(true) => {}
            Ok(false) => return,
            Err(error) => {
                tracing::error!(job = id, ?error, "the job could not be started");
                self.jobs.pause(Duration::from_secs(5)).await;
                return;
            }
        }
        let prompt = comfyui::prompt_id(queue::prompt_bits(self.jobs.instance(), id));
        let mut step = run.resume();
        let mut unreached = 0;
        loop {
            // cancelled or deleted meanwhile
            if !self.jobs.running(id).unwrap_or(true) {
                if run.stops()
                    && let Err(error) = self.comfyui.stop(&prompt).await
                {
                    tracing::warn!(job = id, %error, "ComfyUI was not told to stop the prompt");
                }
                tracing::info!(job = id, "cancelled");
                self.blank_uploads(&job, memory).await;
                self.forget_when_ended(prompt);
                return;
            }
            // whether this step asks ComfyUI anything
            let asks = matches!(step, Step::Submit | Step::Look | Step::Fetch(_));
            let next = match step {
                Step::Submit => match self.graph(&job, memory).await {
                    Ok(graph) => self.submit(&job, &graph, &prompt, &mut run, memory).await,
                    Err(step) => step,
                },
                Step::Look => {
                    self.jobs.pause(comfyui::LOOK).await;
                    run.looked(self.comfyui.look(&prompt).await)
                }
                Step::Fetch(shown) => match self.comfyui.picture(&shown).await {
                    Ok(None) => run.gone(),
                    Ok(Some(bytes)) => {
                        if unreached > 0 {
                            self.jobs.set_comfyui_error(None);
                        }
                        self.keep(&job, &bytes);
                        self.clean(&job, &prompt, memory).await;
                        return;
                    }
                    Err(why) => Step::Unavailable(why),
                },
                Step::Fail(why) => {
                    tracing::warn!(job = id, %why, "failed");
                    memory.files = None;
                    if let Err(error) = self.jobs.failed(id, why) {
                        tracing::error!(job = id, ?error, "the failure was not kept");
                    }
                    self.clean(&job, &prompt, memory).await;
                    return;
                }
                Step::Unavailable(why) => {
                    unreached += 1;
                    tracing::warn!(job = id, %why, "ComfyUI cannot be reached");
                    self.jobs.set_comfyui_error(Some(why));
                    self.jobs.pause(queue::backoff(unreached)).await;
                    run.resume()
                }
            };
            if asks && unreached > 0 && !matches!(next, Step::Unavailable(_)) {
                unreached = 0;
                self.jobs.set_comfyui_error(None);
            }
            step = next;
        }
    }

    /// Gives the graph of `job` to `ComfyUI`, once it has let go of the models of another
    /// family where the desk manages them.
    async fn submit(
        &self,
        job: &Job,
        graph: &serde_json::Value,
        prompt: &str,
        run: &mut Run,
        memory: &mut Memory,
    ) -> Step {
        if let Some(holds) = job.recipe.holds() {
            if queue::free_before(self.manage_models, memory.last, holds) {
                tracing::info!(from = ?memory.last, to = ?holds, "ComfyUI lets go of its models");
                if let Err(why) = self.comfyui.let_go().await {
                    return Step::Unavailable(why);
                }
            }
            memory.last = Some(holds);
        }
        tracing::info!(job = job.id, %prompt, seed = job.seed, "given to ComfyUI");
        run.sent(self.comfyui.submit(graph, prompt).await)
    }

    /// The graph that draws `job`, or what to do instead.
    async fn graph(&self, job: &Job, memory: &mut Memory) -> Result<serde_json::Value, Step> {
        let recipe = &job.recipe;
        if let Some(operation) = recipe.tool {
            return self.tool_graph(recipe, operation, memory).await;
        }
        let model = self.catalog.model(&recipe.model).ok_or_else(|| {
            Step::Fail(format!(
                "there is no model `{}` in the catalogs any more",
                recipe.model
            ))
        })?;
        // what was known lately, unless it lacks a file: a LoRA or ControlNet fetched since, or of
        // a folder not asked of then
        let known = memory.files.take().filter(|(of, since, installed)| {
            *of == model.id
                && since.elapsed() < KNOWN
                && recipe
                    .missing_all(model, &self.catalog, |path| installed.has(path))
                    .is_empty()
        });
        let (since, installed) = if let Some((_, since, installed)) = known {
            (since, installed)
        } else {
            let installed = self
                .comfyui
                .installed(recipe.all_files(model, &self.catalog))
                .await
                .map_err(Step::Unavailable)?;
            (Instant::now(), installed)
        };
        let missing = recipe.missing_all(model, &self.catalog, |path| installed.has(path));
        if !missing.is_empty() {
            return Err(Step::Fail(format!(
                "ComfyUI does not have {}",
                missing.join(", ")
            )));
        }
        let loras: Vec<(String, f64)> = recipe
            .loras
            .iter()
            .filter_map(|lora| Some((installed.name(&lora.file)?.to_owned(), lora.strength)))
            .collect();
        let mut controlnets = Vec::with_capacity(recipe.controlnets.len());
        for slot in &recipe.controlnets {
            let cn = self.catalog.controlnet(&slot.controlnet).ok_or_else(|| {
                Step::Fail(format!(
                    "there is no controlnet `{}` in the catalogs any more",
                    slot.controlnet
                ))
            })?;
            let path = cn.file().ok_or_else(|| {
                Step::Fail(format!("controlnet `{}` has no file", slot.controlnet))
            })?;
            let file = installed
                .name(path)
                .ok_or_else(|| Step::Fail(format!("ComfyUI does not have {path}")))?
                .to_owned();
            let png = self.jobs.control_image(slot.image_id).map_err(|error| {
                Step::Fail(format!(
                    "control image {} cannot be read: {error:?}",
                    slot.image_id
                ))
            })?;
            let image_name = self.upload(&png, memory).await?;
            controlnets.push(graph::ControlInput {
                file,
                union_type: cn.kind.union_type(slot.mode),
                image_name,
                strength: slot.strength,
                start_percent: slot.start_percent,
                end_percent: slot.end_percent,
            });
        }
        let order = Order {
            positive: &recipe.sent.positive,
            negative: &recipe.sent.negative,
            seed: job.seed,
            settings: &recipe.settings,
            gacha: recipe.gacha,
            loras: &loras,
            controlnets: &controlnets,
        };
        let listed = |path: &str| installed.name(path).map(str::to_owned);
        let graph = if let Some(strength) = recipe.strength {
            self.strength_graph(job, model, &order, strength, &installed, memory)
                .await?
        } else if model.family.edits() {
            let pictures = self.uploaded(&recipe.inputs, memory).await?;
            graph::edit(&self.catalog, model, &order, &pictures, &listed)
        } else {
            let pass = match job.kind {
                Kind::Draft => Pass::Gacha,
                Kind::Final => Pass::Final,
            };
            graph::graph(&self.catalog, model, &order, pass, &listed)
        };
        memory.files = Some((model.id.clone(), since, installed));
        graph.map_err(Step::Fail)
    }

    async fn strength_graph(
        &self,
        job: &Job,
        model: &image_desk_catalog::Model,
        order: &Order<'_>,
        strength: f64,
        installed: &Installed,
        memory: &mut Memory,
    ) -> Result<Result<serde_json::Value, String>, Step> {
        let pictures = self.uploaded(&job.recipe.inputs, memory).await?;
        let picture = pictures
            .first()
            .ok_or_else(|| Step::Fail("an edit of no picture".into()))?;
        let listed = |path: &str| installed.name(path).map(str::to_owned);
        if let Some(mask) = self
            .jobs
            .mask_if_any(job.order)
            .map_err(|error| Step::Fail(format!("the mask cannot be read: {error:?}")))?
        {
            let mask = self.upload(&mask, memory).await?;
            Ok(graph::inpaint(
                &self.catalog,
                model,
                order,
                picture,
                &mask,
                strength,
                &listed,
            ))
        } else {
            let source_id = job
                .recipe
                .inputs
                .first()
                .copied()
                .ok_or_else(|| Step::Fail("an img2img of no picture".into()))?;
            let source_size = self
                .jobs
                .size(source_id)
                .unwrap_or((order.settings.width, order.settings.height));
            Ok(graph::img2img(
                &self.catalog,
                model,
                order,
                graph::Img2Img {
                    picture,
                    source_size,
                    denoise: strength,
                },
                Pass::Final,
                &listed,
            ))
        }
    }

    /// The graph that has the tool of `recipe` do `operation` to its picture, or what to do
    /// instead.
    async fn tool_graph(
        &self,
        recipe: &crate::orders::Recipe,
        operation: image_desk_catalog::Operation,
        memory: &mut Memory,
    ) -> Result<serde_json::Value, Step> {
        let tool = self
            .catalog
            .tool(&recipe.model)
            .filter(|tool| tool.kind.operation() == operation)
            .ok_or_else(|| {
                Step::Fail(format!(
                    "there is no tool `{}` that does a {} in the catalogs any more",
                    recipe.model,
                    crate::orders::operation_word(operation)
                ))
            })?;
        let installed = self
            .comfyui
            .installed(tool.files.iter().map(|used| used.path.as_str()))
            .await
            .map_err(Step::Unavailable)?;
        let missing = tool.missing(|path| installed.has(path));
        if !missing.is_empty() {
            return Err(Step::Fail(format!(
                "ComfyUI does not have {}",
                missing.join(", ")
            )));
        }
        let pictures = self.uploaded(&recipe.inputs, memory).await?;
        let picture = pictures
            .first()
            .ok_or_else(|| Step::Fail("the work of a tool on no picture".into()))?;
        let listed = |path: &str| installed.name(path).map(str::to_owned);
        graph::tool(&self.catalog, tool, picture, &listed).map_err(Step::Fail)
    }

    /// Uploads the finished pictures `inputs` an edit is made from into the folder [`UPLOADS`]
    /// of the input of `ComfyUI`, but those uploaded lately, and answers with the names
    /// `LoadImage` loads them by.
    async fn uploaded(&self, inputs: &[i64], memory: &mut Memory) -> Result<Vec<String>, Step> {
        let mut names = Vec::with_capacity(inputs.len());
        for id in inputs {
            let png = self
                .jobs
                .picture(Kind::Final, *id, crate::jobs::Size::Whole)
                .map_err(|error| Step::Fail(format!("picture {id} cannot be read: {error:?}")))?;
            names.push(self.upload(&png, memory).await?);
        }
        Ok(names)
    }

    /// Uploads `png` into the folder [`UPLOADS`] of the input of `ComfyUI`, named by its
    /// SHA-256, unless it was uploaded lately, and answers with the name `LoadImage` loads it
    /// by.
    async fn upload(&self, png: &[u8], memory: &mut Memory) -> Result<String, Step> {
        let name = upload_name(self.jobs.instance(), png);
        let lately = memory
            .uploaded
            .get(&name)
            .filter(|(_, at)| at.elapsed() < UPLOADED)
            .map(|(loaded, _)| loaded.clone());
        if let Some(loaded) = lately {
            return Ok(loaded);
        }
        let loaded = self
            .comfyui
            .upload(UPLOADS, &name, png)
            .await
            .map_err(Step::Unavailable)?;
        tracing::info!(%loaded, "uploaded to ComfyUI");
        memory
            .uploaded
            .insert(name, (loaded.clone(), Instant::now()));
        Ok(loaded)
    }

    /// Takes what `job`, which has ended, left in `ComfyUI` out: its prompt `prompt` from the
    /// history, and the pictures uploaded for it that no job still to be drawn takes. What
    /// `ComfyUI` does not take out is left to whoever runs it.
    async fn clean(&self, job: &Job, prompt: &str, memory: &mut Memory) {
        if let Err(why) = self.comfyui.forget(prompt).await {
            tracing::warn!(job = job.id, %why, "ComfyUI did not take the prompt out of its history");
        }
        self.blank_uploads(job, memory).await;
    }

    /// Takes prompt `prompt`, of a job cancelled, out of the history of `ComfyUI` once it has
    /// ended there (stopped, it is written into the history as it ends), or after [`ENDING`].
    fn forget_when_ended(&self, prompt: String) {
        let comfyui = self.comfyui.clone();
        tokio::spawn(async move {
            let deadline = Instant::now() + ENDING;
            while Instant::now() < deadline {
                match comfyui.look(&prompt).await {
                    Ok(Progress::Working) | Err(_) => {
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                    Ok(_) => break,
                }
            }
            if let Err(why) = comfyui.forget(&prompt).await {
                tracing::warn!(%prompt, %why, "ComfyUI did not take the prompt out of its history");
            }
        });
    }

    /// Writes a blank picture over each picture uploaded for `job` that no job still to be
    /// drawn takes, and forgets that it was uploaded: a job that takes it later uploads it
    /// again.
    async fn blank_uploads(&self, job: &Job, memory: &mut Memory) {
        for (name, source) in self.uploads_of(job) {
            let used = match source {
                UploadSource::Input(id) => self.jobs.still_used(job.order, Some(id)),
                UploadSource::Mask => self.jobs.still_used(job.order, None),
                UploadSource::ControlImage(id) => self.jobs.control_image_still_used(id),
            };
            match used {
                Ok(false) => {}
                Ok(true) => continue,
                Err(error) => {
                    tracing::warn!(
                        job = job.id,
                        ?error,
                        "whether an upload is still used is not known"
                    );
                    continue;
                }
            }
            memory.uploaded.remove(&name);
            match self.comfyui.upload(UPLOADS, &name, &picture::blank()).await {
                Ok(_) => tracing::info!(job = job.id, %name, "an upload is written over"),
                Err(why) => {
                    tracing::warn!(job = job.id, %name, %why, "an upload was not written over");
                }
            }
        }
    }

    /// The names the pictures uploaded for `job` go by, each with what it came from.
    fn uploads_of(&self, job: &Job) -> Vec<(String, UploadSource)> {
        let instance = self.jobs.instance();
        let mut uploads: Vec<(String, UploadSource)> = job
            .recipe
            .inputs
            .iter()
            .filter_map(|id| {
                let png = self
                    .jobs
                    .picture(Kind::Final, *id, crate::jobs::Size::Whole)
                    .ok()?;
                Some((upload_name(instance, &png), UploadSource::Input(*id)))
            })
            .collect();
        if job.recipe.strength.is_some()
            && let Ok(mask) = self.jobs.mask(job.order)
        {
            uploads.push((upload_name(instance, &mask), UploadSource::Mask));
        }
        for slot in &job.recipe.controlnets {
            if let Ok(png) = self.jobs.control_image(slot.image_id) {
                uploads.push((
                    upload_name(instance, &png),
                    UploadSource::ControlImage(slot.image_id),
                ));
            }
        }
        uploads
    }

    /// `drawn`, the picture `ComfyUI` showed for inpaint `job`, with what its mask does not paint
    /// as its picture has it.
    fn kept_outside(&self, job: &Job, drawn: &[u8]) -> Result<Vec<u8>, String> {
        let input = *job
            .recipe
            .inputs
            .first()
            .ok_or("an inpaint of no picture")?;
        let original = self
            .jobs
            .picture(Kind::Final, input, crate::jobs::Size::Whole)
            .map_err(|error| format!("picture {input} cannot be read: {error:?}"))?;
        let mask = self
            .jobs
            .mask(job.order)
            .map_err(|error| format!("the mask cannot be read: {error:?}"))?;
        picture::kept_outside(&original, drawn, &mask)
    }

    /// `larger`, the picture `ComfyUI` showed for the upscale `job`, with the alpha its
    /// picture has grown to its size.
    fn alpha_grown(&self, job: &Job, larger: &[u8]) -> Result<Vec<u8>, String> {
        let input = *job
            .recipe
            .inputs
            .first()
            .ok_or("the work of a tool on no picture")?;
        let original = self
            .jobs
            .picture(Kind::Final, input, crate::jobs::Size::Whole)
            .map_err(|error| format!("picture {input} cannot be read: {error:?}"))?;
        picture::alpha_grown(&original, larger)
    }

    /// Keeps `bytes`, the picture `ComfyUI` showed for `job`, as a small WebP, and a finished
    /// picture as the PNG it is beside it.
    fn keep(&self, job: &Job, bytes: &[u8]) {
        let has_mask = job.recipe.strength.is_some()
            && matches!(self.jobs.mask_if_any(job.order), Ok(Some(_)));
        let kept = match (has_mask, job.recipe.tool) {
            // an inpaint keeps what its mask does not paint as it was, to the bit
            (true, _) => self.kept_outside(job, bytes),
            // an upscale keeps what of its picture is transparent, which its nodes lose
            (_, Some(image_desk_catalog::Operation::Upscale)) => self.alpha_grown(job, bytes),
            _ => Ok(bytes.to_vec()),
        };
        let bytes = match kept {
            Ok(bytes) => bytes,
            Err(why) => {
                if let Err(error) = self.jobs.failed(job.id, why) {
                    tracing::error!(job = job.id, ?error, "the failure was not kept");
                }
                return;
            }
        };
        let bytes = &bytes[..];
        let done = match picture::small(bytes) {
            Ok(small) => {
                let whole = (job.kind == Kind::Final).then_some(bytes);
                self.jobs.drawn(job.id, &small, whole)
            }
            Err(why) => self.jobs.failed(job.id, why).map(|()| false),
        };
        match done {
            Ok(true) => tracing::info!(job = job.id, "drawn"),
            Ok(false) => tracing::info!(job = job.id, "drawn, and no longer wanted"),
            Err(error) => tracing::error!(job = job.id, ?error, "the picture was not kept"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_is_named_by_its_picture_and_the_desk_that_uploads_it() {
        let name = upload_name(0x0123_4567_89ab_cdef, b"a picture");
        let (sum, desk) = name
            .strip_suffix(".png")
            .and_then(|stem| stem.split_once('-'))
            .expect("<sha256>-<desk>.png");
        assert_eq!(sum.len(), 64, "{name}");
        assert!(sum.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
        assert_eq!(desk, "0123456789abcdef");
        assert_eq!(
            name,
            upload_name(0x0123_4567_89ab_cdef, b"a picture"),
            "the same"
        );
        assert_ne!(
            name,
            upload_name(7, b"a picture"),
            "another desk on the same ComfyUI"
        );
        assert_ne!(name, upload_name(0x0123_4567_89ab_cdef, b"another"));
    }
}
