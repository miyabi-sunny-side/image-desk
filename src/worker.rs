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
use crate::queue::{self, AuxStep, Kind, Run, State, Step};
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

/// Ratio divergence threshold above which a `ControlNet` image's aspect ratio is considered
/// significantly mismatched with the target output size (25% difference).
pub const CONTROL_ASPECT_THRESHOLD: f64 = 1.25;

/// Whether a control image of `image_size` has an aspect ratio that diverges from `target_size`
/// by more than [`CONTROL_ASPECT_THRESHOLD`] (in which case ComfyUI's center-crop cuts off edges).
#[must_use]
pub fn control_aspect_mismatch(image_size: (u32, u32), target_size: (u32, u32)) -> bool {
    if image_size.0 == 0 || image_size.1 == 0 || target_size.0 == 0 || target_size.1 == 0 {
        return false;
    }
    let img = f64::from(image_size.0) / f64::from(image_size.1);
    let out = f64::from(target_size.0) / f64::from(target_size.1);
    (img / out).max(out / img) > CONTROL_ASPECT_THRESHOLD
}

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

/// Outcome error for auxiliary pipeline graph execution.
#[derive(Debug)]
enum AuxError {
    /// The record was cancelled or deleted while running.
    Cancelled,
    /// Execution failed with a human-readable reason.
    Failed(String),
}

impl From<String> for AuxError {
    fn from(reason: String) -> Self {
        Self::Failed(reason)
    }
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
                // nothing to draw, or the queue is held: check pose extraction / turnaround pipelines
                Ok(None) => {
                    if self.work_aux(&mut memory).await {
                        continue;
                    }
                    match self.jobs.until_a_hold_ends() {
                        Some(left) => self.jobs.pause(left + Duration::from_secs(1)).await,
                        None => self.jobs.woken().await,
                    }
                }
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
        if model.family == image_desk_catalog::Family::Ideogram46 {
            let support = self
                .comfyui
                .ideogram46_support()
                .await
                .map_err(Step::Unavailable)?;
            let needs_mp = recipe.edit_options.use_magic_prompt()
                && !crate::prompt::is_structured_json(&recipe.sent.positive)
                && model
                    .magic_prompt_lora()
                    .is_some_and(|used| !used.optional || installed.has(&used.path));
            let missing_nodes = support.missing_reasons(needs_mp);
            if !missing_nodes.is_empty() {
                return Err(Step::Fail(format!(
                    "ComfyUI lacks the nodes ideogram-4.6 requires (ComfyUI v0.48+): {}",
                    missing_nodes.join(", ")
                )));
            }
        }
        let loras: Vec<(String, f64)> = recipe
            .loras
            .iter()
            .filter_map(|lora| Some((installed.name(&lora.file)?.to_owned(), lora.strength)))
            .collect();
        let controlnets = self.prepare_controlnets(job, &installed, memory).await?;
        let order = Order {
            positive: &recipe.sent.positive,
            negative: &recipe.sent.negative,
            seed: job.seed,
            settings: &recipe.settings,
            gacha: recipe.gacha,
            loras: &loras,
            controlnets: &controlnets,
            edit_options: recipe.edit_options,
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

    async fn prepare_controlnets(
        &self,
        job: &Job,
        installed: &Installed,
        memory: &mut Memory,
    ) -> Result<Vec<graph::ControlInput>, Step> {
        let recipe = &job.recipe;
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
            if let Some(size) = picture::png_size(&png)
                && control_aspect_mismatch(size, (recipe.settings.width, recipe.settings.height))
            {
                tracing::warn!(
                    job = job.id,
                    control_image = slot.image_id,
                    image_width = size.0,
                    image_height = size.1,
                    target_width = recipe.settings.width,
                    target_height = recipe.settings.height,
                    "control image aspect ratio differs significantly from output size; ComfyUI will center-crop"
                );
            }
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
        Ok(controlnets)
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
        if job.recipe.masked == Some(true) {
            let mask = self
                .jobs
                .mask(job.order)
                .map_err(|error| Step::Fail(format!("the mask cannot be read: {error:?}")))?;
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
        graph::tool_with(&self.catalog, tool, picture, &recipe.tool_options, &listed)
            .map_err(Step::Fail)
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

    /// Uploads `png` via [`Self::upload`] and records its upload filename in `tracked` for
    /// guaranteed cleanup via [`Self::blank_aux_uploads`].
    async fn upload_tracked(
        &self,
        png: &[u8],
        memory: &mut Memory,
        tracked: &mut Vec<String>,
    ) -> Result<String, String> {
        let name = upload_name(self.jobs.instance(), png);
        let loaded = self
            .upload(png, memory)
            .await
            .map_err(|step| format!("{step:?}"))?;
        if !tracked.contains(&name) {
            tracked.push(name);
        }
        Ok(loaded)
    }

    /// Writes a blank picture over `name` in `ComfyUI`'s input folder and evicts it from
    /// `memory.uploaded` so any future job re-uploads the real image.
    async fn blank_upload(&self, name: &str, memory: &mut Memory) {
        memory.uploaded.remove(name);
        match self.comfyui.upload(UPLOADS, name, &picture::blank()).await {
            Ok(_) => tracing::info!(%name, "an upload is written over"),
            Err(why) => {
                tracing::warn!(%name, %why, "an upload was not written over");
            }
        }
    }

    /// Writes a blank picture over every input image uploaded by an auxiliary job.
    async fn blank_aux_uploads(&self, names: &[String], memory: &mut Memory) {
        for name in names {
            self.blank_upload(name, memory).await;
        }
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
            self.blank_upload(&name, memory).await;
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
        if job.recipe.masked == Some(true)
            && let Ok(mask) = self.jobs.mask(job.order)
        {
            uploads.push((upload_name(instance, &mask), UploadSource::Mask));
        }
        let mut seen_controls = std::collections::HashSet::new();
        for slot in &job.recipe.controlnets {
            if seen_controls.insert(slot.image_id)
                && let Ok(png) = self.jobs.control_image(slot.image_id)
            {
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
        let has_mask = job.recipe.masked == Some(true);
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

    /// Runs one pending auxiliary pipeline job (SAM 3D Body pose extraction, MiniMini-H3
    /// turnaround Step 1, or VGGT Step 2) if the queue is not held. Returns `true` if work was
    /// processed.
    async fn work_aux(&self, memory: &mut Memory) -> bool {
        if self.jobs.until_a_hold_ends().is_some() {
            return false;
        }
        if let Ok(Some(job)) = self.jobs.next_pose_extraction() {
            self.run_pose_extraction(job, memory).await;
            return true;
        }
        if let Ok(Some(ta)) = self.jobs.next_turnaround_step1() {
            self.run_turnaround_step1(ta, memory).await;
            return true;
        }
        if let Ok(Some(ta)) = self.jobs.next_turnaround_vggt() {
            self.run_turnaround_vggt(ta, memory).await;
            return true;
        }
        if let Ok(Some(model)) = self.jobs.next_model_3d_meshing() {
            self.run_model_3d_meshing(model, memory).await;
            return true;
        }
        if let Ok(Some(model)) = self.jobs.next_model_3d_rigging() {
            self.run_model_3d_rigging(model, memory).await;
            return true;
        }
        false
    }

    /// Releases VRAM via `ComfyUI::let_go` when switching model families/tools under local
    /// `manage_models` mode, and updates `memory.last`.
    async fn prepare_holds(
        &self,
        holds: crate::orders::Holds,
        memory: &mut Memory,
    ) -> Result<(), String> {
        if queue::free_before(self.manage_models, memory.last, holds) {
            tracing::info!(from = ?memory.last, to = ?holds, "ComfyUI lets go of its models");
            self.comfyui.let_go().await?;
        }
        memory.last = Some(holds);
        Ok(())
    }

    /// Submits `graph` under `prompt`, polls until completion/failure/cancellation using the
    /// same lost-prompt resync and transient-unavailability backoff as [`Self::draw`], and
    /// returns the raw ComfyUI history `outputs` object plus any preview pictures.
    async fn execute_aux_graph(
        &self,
        graph: &serde_json::Value,
        prompt: &str,
        still_active: impl Fn() -> bool,
    ) -> Result<(Vec<comfyui::Picture>, serde_json::Value), AuxError> {
        let mut run = Run::fresh();
        let mut step = run.resume_aux();
        let mut unreached = 0;
        loop {
            if !still_active() {
                if run.stops()
                    && let Err(error) = self.comfyui.stop(prompt).await
                {
                    tracing::warn!(%prompt, %error, "ComfyUI was not told to stop the aux prompt");
                }
                if unreached > 0 {
                    self.jobs.set_comfyui_error(None);
                }
                self.forget_when_ended(prompt.to_owned());
                return Err(AuxError::Cancelled);
            }
            let asks = matches!(step, AuxStep::Submit | AuxStep::Look | AuxStep::Finish(_));
            let next = match step {
                AuxStep::Submit => run.sent_aux(self.comfyui.submit(graph, prompt).await),
                AuxStep::Look => {
                    self.jobs.pause(comfyui::LOOK).await;
                    run.looked_aux(self.comfyui.look(prompt).await)
                }
                AuxStep::Finish(pics) => match self.comfyui.history_entry(prompt).await {
                    Ok(Some(entry)) => {
                        if unreached > 0 {
                            self.jobs.set_comfyui_error(None);
                        }
                        let _ = self.comfyui.forget(prompt).await;
                        return Ok((pics, entry["outputs"].clone()));
                    }
                    Ok(None) => run.gone_aux(),
                    Err(why) => AuxStep::Unavailable(why),
                },
                AuxStep::Fail(why) => {
                    if unreached > 0 {
                        self.jobs.set_comfyui_error(None);
                    }
                    let _ = self.comfyui.forget(prompt).await;
                    return Err(AuxError::Failed(why));
                }
                AuxStep::Unavailable(why) => {
                    unreached += 1;
                    tracing::warn!(%prompt, %why, "ComfyUI cannot be reached for aux job");
                    self.jobs.set_comfyui_error(Some(why));
                    self.jobs.pause(queue::backoff(unreached)).await;
                    run.resume_aux()
                }
            };
            if asks && unreached > 0 && !matches!(next, AuxStep::Unavailable(_)) {
                unreached = 0;
                self.jobs.set_comfyui_error(None);
            }
            step = next;
        }
    }

    /// Executes a SAM 3D Body pose extraction job and stores the resulting `PoseDocument`.
    async fn run_pose_extraction(&self, job: crate::poses::PoseExtraction, memory: &mut Memory) {
        let mut tracked_uploads = Vec::new();
        let active = || {
            self.jobs
                .pose_extraction(job.id)
                .ok()
                .flatten()
                .is_some_and(|e| e.state == "running")
        };
        let result: Result<i64, AuxError> = async {
            let tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == image_desk_catalog::ToolKind::Sam3dBody)
                .ok_or_else(|| "no sam-3d-body tool in catalog".to_owned())?;
            let installed = self
                .comfyui
                .installed(tool.files.iter().map(|u| u.path.as_str()))
                .await?;
            let png = self
                .jobs
                .picture(Kind::Final, job.source_picture, crate::jobs::Size::Whole)
                .map_err(|e| format!("picture {} unreadable: {e:?}", job.source_picture))?;
            let uploaded = self
                .upload_tracked(&png, memory, &mut tracked_uploads)
                .await?;
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::sam3d_body(&self.catalog, tool, &uploaded, &listed)?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::PoseExtract),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x5A3D_0001,
                job.id,
            ));
            let (pics, outputs) = self.execute_aux_graph(&graph, &prompt, active).await?;
            let pose_doc = if let Some(glb) = self.fetch_named_artifact(&outputs, ".glb").await {
                crate::poses::openpose_glb_to_pose_doc(&glb)?
            } else {
                let raw_skeleton = self.fetch_skeleton_json(&outputs).await?;
                crate::poses::sam3d_to_pose_doc(&raw_skeleton)?
            };
            if !active() {
                return Err(AuxError::Cancelled);
            }
            let preview_image = if let Some(first) = pics.first()
                && let Ok(Some(bytes)) = self.comfyui.picture(first).await
                && let Ok(normalized) = picture::normalized(&bytes)
            {
                self.jobs.add_control_image(&normalized).ok().map(|c| c.id)
            } else {
                None
            };
            let unique = self
                .jobs
                .unique_pose_name(&job.name)
                .map_err(|e| format!("{e:?}"))?;
            let pose = self
                .jobs
                .create_pose(&crate::poses::CreatePose {
                    name: unique,
                    reading: String::new(),
                    pose_json: Some(pose_doc),
                    tags: String::new(),
                    openpose_image: None,
                    depth_image: None,
                    normal_image: None,
                    preview_image,
                })
                .map_err(|e| format!("{e:?}"))?;
            Ok(pose.id)
        }
        .await;
        self.blank_aux_uploads(&tracked_uploads, memory).await;
        match result {
            Ok(pose_id) => {
                let _ = self.jobs.finish_pose_extraction(job.id, pose_id);
            }
            Err(AuxError::Cancelled) => {}
            Err(AuxError::Failed(why)) => {
                let _ = self.jobs.fail_pose_extraction(job.id, &why);
            }
        }
    }

    /// Extracts a skeleton JSON payload from ComfyUI `outputs` (either inline text/object or a
    /// saved output file fetched via `GET /view`).
    async fn fetch_skeleton_json(
        &self,
        outputs: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        if let Some(obj) = outputs.as_object() {
            for node_out in obj.values() {
                if let Some(arr) = node_out.get("text").and_then(serde_json::Value::as_array) {
                    for entry in arr {
                        if let Some(s) = entry.as_str()
                            && let Ok(val) = serde_json::from_str::<serde_json::Value>(s)
                        {
                            return Ok(val);
                        }
                    }
                }
                for key in ["files", "skeleton", "json"] {
                    if let Some(arr) = node_out.get(key).and_then(serde_json::Value::as_array)
                        && let Some(first) = arr.first()
                        && let Some(filename) =
                            first.get("filename").and_then(serde_json::Value::as_str)
                    {
                        let pic = comfyui::Picture {
                            filename: filename.to_owned(),
                            subfolder: first
                                .get("subfolder")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            kind: first
                                .get("type")
                                .and_then(serde_json::Value::as_str)
                                .unwrap_or("output")
                                .to_owned(),
                        };
                        if let Ok(Some(bytes)) = self.comfyui.picture(&pic).await
                            && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                        {
                            return Ok(val);
                        }
                    }
                }
            }
        }
        Err("SAM 3D Body produced no skeleton JSON output".into())
    }

    /// Executes Step 1 of a turnaround job (MiniMini-H3 + 360-degree LoRA).
    async fn run_turnaround_step1(&self, ta: crate::turnarounds::Turnaround, memory: &mut Memory) {
        type Step1Output = (Option<Vec<u8>>, Vec<Vec<u8>>);
        let mut tracked_uploads = Vec::new();
        let result: Result<Step1Output, AuxError> = async {
            let tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == image_desk_catalog::ToolKind::MiniminiH3Turnaround)
                .ok_or_else(|| "no minimini-h3-turnaround tool in catalog".to_owned())?;
            let cutout_tool = if ta.cutout {
                Some(
                    self.catalog
                        .tools
                        .iter()
                        .find(|t| t.kind == image_desk_catalog::ToolKind::Ben3)
                        .ok_or_else(|| "no ben3 tool in catalog".to_owned())?,
                )
            } else {
                None
            };
            let files = tool
                .files
                .iter()
                .chain(cutout_tool.into_iter().flat_map(|t| t.files.iter()))
                .map(|u| u.path.as_str());
            let installed = self.comfyui.installed(files).await?;
            let png = self
                .jobs
                .picture(Kind::Final, ta.source_picture, crate::jobs::Size::Whole)
                .map_err(|e| format!("picture {} unreadable: {e:?}", ta.source_picture))?;
            let uploaded = self
                .upload_tracked(&png, memory, &mut tracked_uploads)
                .await?;
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::turnaround_360_with_seed(
                &self.catalog,
                tool,
                &uploaded,
                ta.frame_count,
                cutout_tool,
                ta.seed.unwrap_or(42),
                &listed,
            )?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::Turnaround),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x3600_0001,
                ta.id,
            ));
            let (pics, outputs) = self
                .execute_aux_graph(&graph, &prompt, || {
                    self.jobs
                        .turnaround(ta.id)
                        .ok()
                        .flatten()
                        .is_some_and(|t| t.state == "running")
                })
                .await?;
            let video_mp4 = self.fetch_named_artifact(&outputs, ".mp4").await;
            let indices = crate::turnarounds::select_frame_indices(
                pics.len(),
                usize::try_from(ta.frame_count).unwrap_or(12),
            );
            let mut frames = Vec::with_capacity(indices.len());
            for idx in indices {
                if let Some(bytes) = self.comfyui.picture(&pics[idx]).await? {
                    frames.push(bytes);
                }
            }
            if frames.is_empty() {
                return Err(AuxError::Failed("turnaround produced no frames".into()));
            }
            Ok((video_mp4, frames))
        }
        .await;
        self.blank_aux_uploads(&tracked_uploads, memory).await;
        match result {
            Ok((video_mp4, frames)) => {
                let _ = self
                    .jobs
                    .finish_turnaround_step1(ta.id, video_mp4.as_deref(), &frames);
            }
            Err(AuxError::Cancelled) => {}
            Err(AuxError::Failed(why)) => {
                let _ = self.jobs.fail_turnaround_step1(ta.id, &why);
            }
        }
    }

    /// Executes Step 2 of a turnaround job (VGGT multiview camera, depth, and 3D pointcloud).
    async fn run_turnaround_vggt(&self, ta: crate::turnarounds::Turnaround, memory: &mut Memory) {
        type VggtOutput = (Option<Vec<u8>>, Option<Vec<u8>>, Vec<Vec<u8>>);
        let mut tracked_uploads = Vec::new();
        let result: Result<VggtOutput, AuxError> = async {
            let tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == image_desk_catalog::ToolKind::VggtGeometry)
                .ok_or_else(|| "no vggt-geometry tool in catalog".to_owned())?;
            let installed = self
                .comfyui
                .installed(tool.files.iter().map(|u| u.path.as_str()))
                .await?;
            let mut uploaded_frames = Vec::with_capacity(ta.frames.len());
            for idx in 0..ta.frames.len() {
                let bytes = self
                    .jobs
                    .turnaround_frame(ta.id, idx)
                    .map_err(|e| format!("frame {idx} unreadable: {e:?}"))?;
                let name = self
                    .upload_tracked(&bytes, memory, &mut tracked_uploads)
                    .await?;
                uploaded_frames.push(name);
            }
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::vggt_estimate(&self.catalog, tool, &uploaded_frames, &listed)?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::Vggt),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x3600_0002,
                ta.id,
            ));
            let (pics, outputs) = self
                .execute_aux_graph(&graph, &prompt, || {
                    self.jobs
                        .turnaround(ta.id)
                        .ok()
                        .flatten()
                        .is_some_and(|t| t.vggt_state == "running")
                })
                .await?;
            let mut depth_maps = Vec::with_capacity(pics.len());
            for pic in &pics {
                if let Ok(Some(bytes)) = self.comfyui.picture(pic).await {
                    depth_maps.push(bytes);
                }
            }
            let cameras = self.fetch_named_artifact(&outputs, ".json").await;
            let pointcloud = self.fetch_named_artifact(&outputs, ".ply").await;
            Ok((cameras, pointcloud, depth_maps))
        }
        .await;
        self.blank_aux_uploads(&tracked_uploads, memory).await;
        match result {
            Ok((cameras, pointcloud, depth_maps)) => {
                let _ = self.jobs.finish_turnaround_vggt(
                    ta.id,
                    cameras.as_deref(),
                    pointcloud.as_deref(),
                    &depth_maps,
                );
            }
            Err(AuxError::Cancelled) => {}
            Err(AuxError::Failed(why)) => {
                let _ = self.jobs.fail_turnaround_vggt(ta.id, &why);
            }
        }
    }

    async fn fetch_named_artifact(
        &self,
        outputs: &serde_json::Value,
        ext: &str,
    ) -> Option<Vec<u8>> {
        for pic in comfyui::artifact_entries(outputs, ext) {
            if let Ok(Some(bytes)) = self.comfyui.picture(&pic).await {
                return Some(bytes);
            }
        }
        None
    }

    async fn upload_model_3d_inputs(
        &self,
        model: &crate::models3d::Model3d,
        memory: &mut Memory,
        tracked: &mut Vec<String>,
    ) -> Result<(Vec<String>, Option<String>, Option<Vec<u8>>), String> {
        let mut uploaded = Vec::new();
        let mut cameras_json = None;
        let mut preview_webp = None;
        if let Some(ta_id) = model.source_turnaround {
            let ta = self
                .jobs
                .turnaround(ta_id)
                .map_err(|e| format!("{e:?}"))?
                .ok_or_else(|| format!("turnaround {ta_id} not found"))?;
            for idx in 0..ta.frames.len() {
                let bytes = self
                    .jobs
                    .turnaround_frame(ta_id, idx)
                    .map_err(|e| format!("frame {idx} unreadable: {e:?}"))?;
                if preview_webp.is_none() {
                    preview_webp = picture::small(&bytes).ok();
                }
                let name = self.upload_tracked(&bytes, memory, tracked).await?;
                uploaded.push(name);
            }
            if let Ok(cam_bytes) = self.jobs.turnaround_vggt_cameras(ta_id) {
                cameras_json = String::from_utf8(cam_bytes).ok();
            }
            Ok((uploaded, cameras_json, preview_webp))
        } else if let Some(pic_id) = model.source_picture {
            let png = self
                .jobs
                .picture(Kind::Final, pic_id, crate::jobs::Size::Whole)
                .map_err(|e| format!("picture {pic_id} unreadable: {e:?}"))?;
            preview_webp = picture::small(&png).ok();
            let name = self.upload_tracked(&png, memory, tracked).await?;
            uploaded.push(name);
            Ok((uploaded, None, preview_webp))
        } else {
            Err("3D model has neither source_picture nor source_turnaround".into())
        }
    }

    /// Executes Step 1 of 3D model generation (`TRELLIS.2` or `Hunyuan3D`): produces `raw.glb`
    /// and transitions to `rigging` (or `ready` if `rig_backend == "none"`).
    async fn run_model_3d_meshing(&self, model: crate::models3d::Model3d, memory: &mut Memory) {
        let mut tracked_uploads = Vec::new();
        let result: Result<(Vec<u8>, Option<Vec<u8>>), AuxError> = async {
            let kind = match model.mesh_backend.as_str() {
                "trellis2" => image_desk_catalog::ToolKind::Trellis2,
                "hunyuan3d" => image_desk_catalog::ToolKind::Hunyuan3d,
                other => {
                    return Err(AuxError::Failed(format!(
                        "unsupported mesh_backend `{other}`"
                    )));
                }
            };
            let tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == kind)
                .ok_or_else(|| format!("no {kind:?} tool in catalog"))?;
            let cutout_tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == image_desk_catalog::ToolKind::Ben3);
            let files = tool
                .files
                .iter()
                .chain(cutout_tool.into_iter().flat_map(|t| t.files.iter()))
                .map(|u| u.path.as_str());
            let installed = self.comfyui.installed(files).await?;
            let (uploaded, cameras_json, preview_webp) = self
                .upload_model_3d_inputs(&model, memory, &mut tracked_uploads)
                .await?;

            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let ben3 = cutout_tool.filter(|t| t.missing(|p| installed.has(p)).is_empty());
            let graph = graph::mesh_3d(
                &self.catalog,
                tool,
                &uploaded,
                cameras_json.as_deref(),
                ben3,
                &listed,
            )?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::Mesh3d),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x3D00_0001,
                model.id,
            ));
            let (_pics, outputs) = self
                .execute_aux_graph(&graph, &prompt, || {
                    self.jobs
                        .model_3d(model.id)
                        .ok()
                        .flatten()
                        .is_some_and(|m| m.state == "meshing")
                })
                .await?;
            let glb = self
                .fetch_named_artifact(&outputs, ".glb")
                .await
                .ok_or_else(|| "mesh generation produced no .glb artifact".to_owned())?;
            Ok((glb, preview_webp))
        }
        .await;
        self.blank_aux_uploads(&tracked_uploads, memory).await;
        match result {
            Ok((raw_glb, preview_webp)) => {
                let _ =
                    self.jobs
                        .finish_model_3d_meshing(model.id, &raw_glb, preview_webp.as_deref());
            }
            Err(AuxError::Cancelled) => {}
            Err(AuxError::Failed(why)) => {
                let _ = self.jobs.fail_model_3d(model.id, &why);
            }
        }
    }

    /// Executes Step 2 of 3D model generation (`UniRig` or `Make-It-Animatable`): uploads the
    /// saved `raw.glb` to ComfyUI's `input/3d/` folder, runs auto-rigging, and writes
    /// `rigged.<ext>`. Preserves `raw.glb` on failure so the user can retry with another backend.
    async fn run_model_3d_rigging(&self, model: crate::models3d::Model3d, memory: &mut Memory) {
        let mut uploaded_mesh_name: Option<String> = None;
        let result: Result<(&'static str, Vec<u8>), AuxError> = async {
            let (kind, out_ext, dot_ext) = match model.rig_backend.as_str() {
                "unirig" => (image_desk_catalog::ToolKind::UniRig, "fbx", ".fbx"),
                "make-it-animatable" => (
                    image_desk_catalog::ToolKind::MakeItAnimatable,
                    "glb",
                    ".glb",
                ),
                other => {
                    return Err(AuxError::Failed(format!(
                        "unsupported rig_backend `{other}`"
                    )));
                }
            };
            let tool = self
                .catalog
                .tools
                .iter()
                .find(|t| t.kind == kind)
                .ok_or_else(|| format!("no {kind:?} tool in catalog"))?;
            let installed = self
                .comfyui
                .installed(tool.files.iter().map(|u| u.path.as_str()))
                .await?;
            let raw_path = self.jobs.model3d_dir(model.id).join("raw.glb");
            let raw_bytes = std::fs::read(&raw_path)
                .map_err(|_| AuxError::Failed("raw.glb is missing".into()))?;
            let mesh_file_name =
                format!("image-desk-{:016x}-{}.glb", self.jobs.instance(), model.id);
            let uploaded_path = self
                .comfyui
                .upload_file("3d", &mesh_file_name, "model/gltf-binary", &raw_bytes)
                .await?;
            uploaded_mesh_name = Some(mesh_file_name);
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::rig_3d(&self.catalog, tool, &uploaded_path, &listed)?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::Rig3d),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x3D00_0002,
                model.id,
            ));
            let (_pics, outputs) = self
                .execute_aux_graph(&graph, &prompt, || {
                    self.jobs
                        .model_3d(model.id)
                        .ok()
                        .flatten()
                        .is_some_and(|m| m.state == "rigging")
                })
                .await?;
            let fetched = if let Some(bytes) = self.fetch_named_artifact(&outputs, dot_ext).await {
                Some((out_ext, bytes))
            } else if dot_ext != ".glb" {
                self.fetch_named_artifact(&outputs, ".glb")
                    .await
                    .map(|bytes| ("glb", bytes))
            } else {
                None
            };
            let (actual_format, rigged) =
                fetched.ok_or_else(|| format!("auto-rigging produced no {dot_ext} artifact"))?;
            Ok((actual_format, rigged))
        }
        .await;
        if let Some(mesh_file_name) = uploaded_mesh_name {
            let _ = self
                .comfyui
                .upload_file("3d", &mesh_file_name, "application/octet-stream", &[])
                .await;
        }
        match result {
            Ok((format, bytes)) => {
                let _ = self.jobs.finish_model_3d_rigging(model.id, format, &bytes);
            }
            Err(AuxError::Cancelled) => {}
            Err(AuxError::Failed(why)) => {
                let _ = self.jobs.fail_model_3d(model.id, &why);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Json, Router,
        body::Bytes,
        extract::{Path, Query, State},
        http::StatusCode,
        response::IntoResponse,
        routing::{get, post},
    };
    use serde_json::{Value, json};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};
    use tokio::net::TcpListener;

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

    #[derive(Clone, Copy)]
    enum MockMode {
        /// Accepts prompts, but never lists them in history or queue -> `Progress::Unknown`.
        LosePrompts,
        /// Fails the first `fail_history` history requests with 503, then completes with `outputs`.
        CompleteAfterOutage { fail_history: usize },
        /// Holds prompts in `queue_running` until interrupted or deleted.
        HoldRunning,
    }

    struct MockComfyState {
        mode: MockMode,
        prompts_submitted: usize,
        history_calls: usize,
        stopped: Vec<String>,
        viewed: Vec<String>,
        uploads: HashMap<String, Vec<u8>>,
        running: Option<String>,
        outputs: Value,
        artifacts: HashMap<String, Vec<u8>>,
    }

    fn test_catalog() -> Arc<Catalog> {
        let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        Arc::new(
            image_desk_catalog::parse(&format!(
                "\
files:
  detection/sam_3d_body_dinov3_bf16.safetensors: {{url: https://example.com/sam3d, sha256: {sum}, size: 1, role: model}}
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {{url: https://example.com/h3, sha256: {sum}, size: 1, role: model}}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {{url: https://example.com/lora, sha256: {sum}, size: 1, role: lora}}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {{url: https://example.com/clip, sha256: {sum}, size: 1, role: text_encoder}}
  vae/minimax_h3_video_vae_fp16.safetensors: {{url: https://example.com/h3vae, sha256: {sum}, size: 1, role: vae}}
  diffusion_models/trellis_2_int8_convrot.safetensors: {{url: https://example.com/t2, sha256: {sum}, size: 1, role: model}}
  clip_vision/dino_v3_L_naf_fp32.safetensors: {{url: https://example.com/dino, sha256: {sum}, size: 1, role: clip_vision}}
  vae/trellis_2_shape_vae_bf16.safetensors: {{url: https://example.com/t2shape, sha256: {sum}, size: 1, role: vae}}
  vae/trellis_2_texture_vae_bf16.safetensors: {{url: https://example.com/t2tex, sha256: {sum}, size: 1, role: vae}}
  unirig/skeleton.safetensors: {{url: https://example.com/ur-skel, sha256: {sum}, size: 1, role: model}}
  unirig/skin.safetensors: {{url: https://example.com/ur-skin, sha256: {sum}, size: 1, role: model}}
  make_it_animatable/mia.safetensors: {{url: https://example.com/mia, sha256: {sum}, size: 1, role: model}}
tools:
  - id: sam3d
    kind: sam-3d-body
    name: SAM 3D Body
    files: [{{path: detection/sam_3d_body_dinov3_bf16.safetensors}}]
  - id: turnaround
    kind: minimini-h3-turnaround
    name: MiniMini-H3 360
    files:
      - path: diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors
      - path: loras/minimax_h3_flf2v_lora_v1.safetensors
      - path: text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      - path: vae/minimax_h3_video_vae_fp16.safetensors
  - id: trellis2
    kind: trellis2
    name: TRELLIS.2
    files:
      - path: diffusion_models/trellis_2_int8_convrot.safetensors
      - path: clip_vision/dino_v3_L_naf_fp32.safetensors
      - path: vae/trellis_2_shape_vae_bf16.safetensors
      - path: vae/trellis_2_texture_vae_bf16.safetensors
  - id: unirig
    kind: unirig
    name: UniRig
    files: [{{path: unirig/skeleton.safetensors}}, {{path: unirig/skin.safetensors}}]
  - id: mia
    kind: make-it-animatable
    name: Make-It-Animatable
    files: [{{path: make_it_animatable/mia.safetensors}}]
"
            ))
            .expect("catalog"),
        )
    }

    fn sample_png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 8, 8);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer.write_image_data(&[90u8; 8 * 8 * 3]).expect("pixels");
        writer.finish().expect("png");
        out
    }

    fn parse_uploaded_file(body: &[u8]) -> (String, String, Vec<u8>) {
        // Minimal parser matching ComfyUi::upload multipart body (subfolder + image parts).
        let text = String::from_utf8_lossy(body);
        let boundary = text.lines().next().unwrap_or("").trim().to_owned();
        let delim = boundary.as_bytes();
        let mut subfolder = String::new();
        let mut filename = String::new();
        let mut data = Vec::new();
        let mut pos = 0;
        while let Some(found) = body[pos..].windows(delim.len()).position(|w| w == delim) {
            let start = pos + found + delim.len();
            if body.get(start..start + 2) == Some(b"--") {
                break;
            }
            let head_start = if body.get(start..start + 2) == Some(b"\r\n") {
                start + 2
            } else {
                start + 1
            };
            let Some(next) = body[head_start..]
                .windows(delim.len())
                .position(|w| w == delim)
            else {
                break;
            };
            let part = &body[head_start..head_start + next];
            let part = part.strip_suffix(b"\r\n").unwrap_or(part);
            if let Some(sep) = part.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&part[..sep]);
                let payload = &part[sep + 4..];
                if headers.contains("name=\"subfolder\"") {
                    subfolder = String::from_utf8_lossy(payload).trim().to_owned();
                } else if headers.contains("name=\"image\"") {
                    if let Some(after) = headers.split("filename=\"").nth(1)
                        && let Some((fname, _)) = after.split_once('"')
                    {
                        filename = fname.to_owned();
                    }
                    data = payload.to_vec();
                }
            }
            pos = head_start + next;
        }
        (subfolder, filename, data)
    }

    async fn mock_object_info(Path(node): Path<String>) -> Json<Value> {
        let body = match node.as_str() {
            "SAM3DBody_Loader" => json!({
                "SAM3DBody_Loader": {"input": {"required": {"model_file": [["sam_3d_body_dinov3_bf16.safetensors"]]}}}
            }),
            "UNETLoader" => json!({
                "UNETLoader": {"input": {"required": {"unet_name": [["trellis_2_int8_convrot.safetensors", "minimini-h3-fl2va-svdq-v1.0.safetensors"]]}}}
            }),
            "CLIPVisionLoader" => json!({
                "CLIPVisionLoader": {"input": {"required": {"clip_name": [["dino_v3_L_naf_fp32.safetensors"]]}}}
            }),
            "CLIPLoader" => json!({
                "CLIPLoader": {"input": {"required": {"clip_name": [["qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors"]]}}}
            }),
            "VAELoader" => json!({
                "VAELoader": {"input": {"required": {"vae_name": [["trellis_2_shape_vae_bf16.safetensors", "trellis_2_texture_vae_bf16.safetensors", "minimax_h3_video_vae_fp16.safetensors"]]}}}
            }),
            "LoraLoaderModelOnly" => json!({
                "LoraLoaderModelOnly": {"input": {"required": {"lora_name": [["minimax_h3_flf2v_lora_v1.safetensors"]]}}}
            }),
            _ => json!({}),
        };
        Json(body)
    }

    async fn mock_prompt(
        State(st): State<Arc<Mutex<MockComfyState>>>,
        Json(body): Json<Value>,
    ) -> Json<Value> {
        let id = body["prompt_id"].as_str().unwrap_or_default().to_owned();
        let mut st = st.lock().unwrap();
        st.prompts_submitted += 1;
        if matches!(st.mode, MockMode::HoldRunning) {
            st.running = Some(id.clone());
        }
        Json(json!({"prompt_id": id, "number": st.prompts_submitted, "node_errors": {}}))
    }

    async fn mock_history(
        State(st): State<Arc<Mutex<MockComfyState>>>,
        Path(id): Path<String>,
    ) -> axum::response::Response {
        let mut st = st.lock().unwrap();
        st.history_calls += 1;
        match st.mode {
            MockMode::LosePrompts | MockMode::HoldRunning => Json(json!({})).into_response(),
            MockMode::CompleteAfterOutage { fail_history } => {
                if st.history_calls <= fail_history {
                    (StatusCode::SERVICE_UNAVAILABLE, "outage").into_response()
                } else {
                    let outputs = st.outputs.clone();
                    Json(json!({
                        id: {
                            "status": {"status_str": "success", "completed": true, "messages": []},
                            "outputs": outputs
                        }
                    }))
                    .into_response()
                }
            }
        }
    }

    async fn mock_queue_get(State(st): State<Arc<Mutex<MockComfyState>>>) -> Json<Value> {
        let st = st.lock().unwrap();
        let running: Vec<Value> = st
            .running
            .iter()
            .map(|id| json!([0, id, {}, {}, []]))
            .collect();
        Json(json!({"queue_running": running, "queue_pending": []}))
    }

    async fn mock_queue_post(
        State(st): State<Arc<Mutex<MockComfyState>>>,
        Json(body): Json<Value>,
    ) -> StatusCode {
        let mut st = st.lock().unwrap();
        for id in body["delete"].as_array().into_iter().flatten() {
            if let Some(s) = id.as_str() {
                st.stopped.push(s.to_owned());
            }
        }
        StatusCode::OK
    }

    async fn mock_interrupt(
        State(st): State<Arc<Mutex<MockComfyState>>>,
        body: Bytes,
    ) -> StatusCode {
        let mut st = st.lock().unwrap();
        let val: Value = serde_json::from_slice(&body).unwrap_or_default();
        if let Some(s) = val["prompt_id"].as_str() {
            st.stopped.push(s.to_owned());
        }
        st.running = None;
        StatusCode::OK
    }

    async fn mock_upload(State(st): State<Arc<Mutex<MockComfyState>>>, body: Bytes) -> Json<Value> {
        let (subfolder, filename, data) = parse_uploaded_file(&body);
        let key = if subfolder.is_empty() {
            filename.clone()
        } else {
            format!("{subfolder}/{filename}")
        };
        st.lock().unwrap().uploads.insert(key, data);
        Json(json!({"name": filename, "subfolder": subfolder, "type": "input"}))
    }

    async fn mock_view(
        State(st): State<Arc<Mutex<MockComfyState>>>,
        Query(q): Query<HashMap<String, String>>,
    ) -> axum::response::Response {
        let name = q.get("filename").cloned().unwrap_or_default();
        let mut st = st.lock().unwrap();
        st.viewed.push(name.clone());
        match st.artifacts.get(&name) {
            Some(bytes) => (StatusCode::OK, bytes.clone()).into_response(),
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }

    async fn start_mock_comfy(state: Arc<Mutex<MockComfyState>>) -> String {
        let app = Router::new()
            .route("/object_info/{node}", get(mock_object_info))
            .route("/prompt", post(mock_prompt))
            .route("/history/{id}", get(mock_history))
            .route("/history", post(|| async { Json(json!({})) }))
            .route("/queue", get(mock_queue_get).post(mock_queue_post))
            .route("/interrupt", post(mock_interrupt))
            .route("/upload/image", post(mock_upload))
            .route("/view", get(mock_view))
            .with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move { axum::serve(listener, app).await });
        format!("http://{addr}")
    }

    fn test_worker(base: &str) -> (tempfile::TempDir, Jobs, Worker, i64) {
        let dir = tempfile::tempdir().expect("tempdir");
        let conn = crate::db::memory();
        let jobs = Jobs::new(conn, &dir.path().join("pictures")).expect("jobs");
        let imported = picture::imported(&sample_png()).expect("import");
        let pic = jobs.import("src.png", &imported).expect("import to shelf");
        let worker = Worker {
            jobs: jobs.clone(),
            comfyui: ComfyUi::new(base, reqwest::Client::new()),
            catalog: test_catalog(),
            manage_models: false,
        };
        (dir, jobs, worker, pic.id)
    }

    #[tokio::test]
    async fn aux_graph_stops_after_lost_prompts_and_blanks_uploads() {
        let state = Arc::new(Mutex::new(MockComfyState {
            mode: MockMode::LosePrompts,
            prompts_submitted: 0,
            history_calls: 0,
            stopped: Vec::new(),
            viewed: Vec::new(),
            uploads: HashMap::new(),
            running: None,
            outputs: json!({}),
            artifacts: HashMap::new(),
        }));
        let base = start_mock_comfy(state.clone()).await;
        let (_dir, jobs, worker, pic_id) = test_worker(&base);

        let created = jobs
            .create_generated_model_3d(&crate::models3d::NewGenerated {
                name: "Lost Prompt Model",
                reading: "",
                character_id: None,
                source_picture: Some(pic_id),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            })
            .expect("create");
        let claimed = jobs.next_model_3d_meshing().expect("claim").unwrap();
        let mut memory = Memory::default();

        tokio::time::timeout(
            Duration::from_secs(5),
            worker.run_model_3d_meshing(claimed, &mut memory),
        )
        .await
        .expect("must terminate rather than loop forever on Progress::Unknown");

        let updated = jobs.model_3d(created.id).unwrap().unwrap();
        assert_eq!(updated.state, "failed");
        assert!(
            updated.error.as_deref().is_some_and(|e| e.contains("lost")),
            "error explains lost prompt: {:?}",
            updated.error
        );
        let st = state.lock().unwrap();
        assert_eq!(
            st.prompts_submitted,
            usize::try_from(queue::LOST_MOST + 1).unwrap()
        );
        assert!(
            !st.uploads.is_empty(),
            "input image was uploaded during meshing"
        );
        for bytes in st.uploads.values() {
            assert_eq!(
                bytes.as_slice(),
                picture::blank().as_slice(),
                "uploaded input image must be overwritten with blank PNG after failure"
            );
        }
        assert!(memory.uploaded.is_empty());
    }

    #[tokio::test]
    async fn aux_graph_retries_outage_and_blanks_uploads_after_success() {
        let glb_bytes = b"glTF\x02\x00\x00\x00mesh-data".to_vec();
        let mut artifacts = HashMap::new();
        artifacts.insert("mesh.glb".to_owned(), glb_bytes.clone());
        let state = Arc::new(Mutex::new(MockComfyState {
            mode: MockMode::CompleteAfterOutage { fail_history: 1 },
            prompts_submitted: 0,
            history_calls: 0,
            stopped: Vec::new(),
            viewed: Vec::new(),
            uploads: HashMap::new(),
            running: None,
            outputs: json!({
                "mesh": {"files": [{"filename": "mesh.glb", "subfolder": "", "type": "output"}]}
            }),
            artifacts,
        }));
        let base = start_mock_comfy(state.clone()).await;
        let (_dir, jobs, worker, pic_id) = test_worker(&base);

        let created = jobs
            .create_generated_model_3d(&crate::models3d::NewGenerated {
                name: "Recovered Model",
                reading: "",
                character_id: None,
                source_picture: Some(pic_id),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            })
            .expect("create");
        let claimed = jobs.next_model_3d_meshing().expect("claim").unwrap();
        let mut memory = Memory::default();

        tokio::time::timeout(
            Duration::from_secs(5),
            worker.run_model_3d_meshing(claimed, &mut memory),
        )
        .await
        .expect("recovers from transient 503");

        let updated = jobs.model_3d(created.id).unwrap().unwrap();
        assert_eq!(updated.state, "rigging");
        assert!(updated.has_raw);
        assert_eq!(
            std::fs::read(jobs.model3d_dir(created.id).join("raw.glb")).unwrap(),
            glb_bytes
        );
        assert!(jobs.model3d_dir(created.id).join("preview.webp").is_file());
        assert_eq!(jobs.status().unwrap().comfyui_error, None);
        let st = state.lock().unwrap();
        assert_eq!(st.prompts_submitted, 1, "does not double-submit on 503");
        for bytes in st.uploads.values() {
            assert_eq!(
                bytes.as_slice(),
                picture::blank().as_slice(),
                "uploaded input image must be overwritten with blank PNG after success"
            );
        }
    }

    #[tokio::test]
    async fn rigging_glb_fallback_writes_rigged_glb_and_sets_format_glb_without_eager_fetch() {
        let glb_bytes = b"glTF\x02\x00\x00\x00rigged-glb".to_vec();
        let fbx_bytes = b"Kaydara FBX Binary  \0rigged-fbx".to_vec();

        // Case 1: UniRig (prefers .fbx) falls back to .glb -> saved as rigged.glb with format="glb"
        let mut artifacts = HashMap::new();
        artifacts.insert("fallback.glb".to_owned(), glb_bytes.clone());
        let state = Arc::new(Mutex::new(MockComfyState {
            mode: MockMode::CompleteAfterOutage { fail_history: 0 },
            prompts_submitted: 0,
            history_calls: 0,
            stopped: Vec::new(),
            viewed: Vec::new(),
            uploads: HashMap::new(),
            running: None,
            outputs: json!({
                "export": {"files": [{"filename": "fallback.glb", "subfolder": "", "type": "output"}]}
            }),
            artifacts,
        }));
        let base = start_mock_comfy(state.clone()).await;
        let (_dir, jobs, worker, pic_id) = test_worker(&base);

        let created = jobs
            .create_generated_model_3d(&crate::models3d::NewGenerated {
                name: "Fallback Rig",
                reading: "",
                character_id: None,
                source_picture: Some(pic_id),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            })
            .expect("create");
        let _ = jobs.next_model_3d_meshing().unwrap().unwrap();
        jobs.finish_model_3d_meshing(created.id, b"glTF\x02\x00\x00\x00raw", None)
            .expect("finish meshing");
        let rig_job = jobs.next_model_3d_rigging().unwrap().unwrap();
        let mut memory = Memory::default();
        worker.run_model_3d_rigging(rig_job, &mut memory).await;

        let ready = jobs.model_3d(created.id).unwrap().unwrap();
        assert_eq!(ready.state, "ready");
        assert!(ready.rigged);
        assert_eq!(ready.format, "glb");
        assert_eq!(
            std::fs::read(jobs.model3d_dir(created.id).join("rigged.glb")).unwrap(),
            glb_bytes
        );
        assert!(
            !jobs.model3d_dir(created.id).join("rigged.fbx").exists(),
            "GLB bytes must never be written as rigged.fbx"
        );

        // Case 2: Re-rig when both .fbx and .glb are present -> lazily fetches ONLY .fbx, sets
        // format="fbx", and removes stale rigged.glb
        {
            let mut st = state.lock().unwrap();
            st.viewed.clear();
            st.artifacts.insert("out.fbx".to_owned(), fbx_bytes.clone());
            st.outputs = json!({
                "export": {
                    "files": [
                        {"filename": "out.fbx", "subfolder": "", "type": "output"},
                        {"filename": "fallback.glb", "subfolder": "", "type": "output"}
                    ]
                }
            });
        }
        let queued = jobs
            .queue_model_3d_rig(created.id, "unirig")
            .expect("rerig");
        worker.run_model_3d_rigging(queued, &mut memory).await;

        let ready_fbx = jobs.model_3d(created.id).unwrap().unwrap();
        assert_eq!(ready_fbx.format, "fbx");
        assert_eq!(
            std::fs::read(jobs.model3d_dir(created.id).join("rigged.fbx")).unwrap(),
            fbx_bytes
        );
        assert!(
            !jobs.model3d_dir(created.id).join("rigged.glb").exists(),
            "stale rigged.glb removed when format changes to fbx"
        );
        let st = state.lock().unwrap();
        assert_eq!(
            st.viewed,
            vec!["out.fbx".to_owned()],
            "fallback .glb must not be eagerly fetched when .fbx succeeded"
        );
        // Rigging uploaded `raw.glb` to ComfyUI `input/3d/` and cleared it afterward.
        assert!(
            st.uploads.keys().any(|k| {
                k.starts_with("3d/")
                    && std::path::Path::new(k)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("glb"))
            }),
            "raw.glb must be uploaded to ComfyUI input/3d/: {:?}",
            st.uploads.keys().collect::<Vec<_>>()
        );
    }

    #[tokio::test]
    async fn comfyui_3d_output_key_and_turnaround_mp4_are_fetched_by_worker() {
        let mut gltf_json = serde_json::to_vec(&json!({
            "asset": {"version": "2.0"},
            "nodes": [
                {"name": "openpose_Neck", "translation": [0.0, 1.42, 0.0]},
                {"name": "openpose_LShoulder", "translation": [0.17, 1.42, 0.0]},
                {"name": "openpose_LElbow", "translation": [0.17, 1.69, 0.0]},
                {"name": "openpose_RShoulder", "translation": [-0.17, 1.42, 0.0]},
                {"name": "openpose_LHip", "translation": [0.10, 0.94, 0.0]},
                {"name": "openpose_RHip", "translation": [-0.10, 0.94, 0.0]}
            ]
        }))
        .unwrap();
        while !gltf_json.len().is_multiple_of(4) {
            gltf_json.push(b' ');
        }
        let mut pose_glb = Vec::new();
        pose_glb.extend_from_slice(b"glTF");
        pose_glb.extend_from_slice(&2u32.to_le_bytes());
        pose_glb.extend_from_slice(&(u32::try_from(20 + gltf_json.len()).unwrap()).to_le_bytes());
        pose_glb.extend_from_slice(&(u32::try_from(gltf_json.len()).unwrap()).to_le_bytes());
        pose_glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        pose_glb.extend_from_slice(&gltf_json);

        let png_bytes = sample_png();
        let mp4_bytes = b"\x00\x00\x00\x18ftypmp42testmp4".to_vec();
        let mut artifacts = HashMap::new();
        artifacts.insert("pose.glb".to_owned(), pose_glb);
        artifacts.insert("frame0.png".to_owned(), png_bytes.clone());
        artifacts.insert("orbit.mp4".to_owned(), mp4_bytes.clone());

        let state = Arc::new(Mutex::new(MockComfyState {
            mode: MockMode::CompleteAfterOutage { fail_history: 0 },
            prompts_submitted: 0,
            history_calls: 0,
            stopped: Vec::new(),
            viewed: Vec::new(),
            uploads: HashMap::new(),
            running: None,
            outputs: json!({
                "save-pose": {"3d": [{"filename": "pose.glb", "subfolder": "", "type": "output"}]},
                "picture": {"images": [{"filename": "frame0.png", "subfolder": "", "type": "temp"}]}
            }),
            artifacts,
        }));
        let base = start_mock_comfy(state.clone()).await;
        let (_dir, jobs, worker, pic_id) = test_worker(&base);
        let mut memory = Memory::default();

        // 1. SAM 3D Body reads `"3d"` GLB output from ComfyUI v0.47.1 SaveGLB.
        let ext = jobs.create_pose_extraction(pic_id, "Core SAM3D").unwrap();
        let claimed = jobs.next_pose_extraction().unwrap().unwrap();
        assert_eq!(claimed.id, ext.id);
        worker.run_pose_extraction(claimed, &mut memory).await;
        let finished = jobs.pose_extraction(ext.id).unwrap().unwrap();
        assert_eq!(finished.state, "done", "error={:?}", finished.error);
        let pose_id = finished.pose_id.expect("pose created");
        let pose = jobs.pose(pose_id).unwrap().unwrap();
        let doc = pose.pose_json.expect("pose_json");
        let l_arm = doc["actors"][0]["bones"]["leftUpperArm"]
            .as_array()
            .unwrap();
        assert!(
            l_arm[2].as_f64().unwrap() > 0.7,
            "left arm raised rotation solved from GLB: {l_arm:?}"
        );

        // 2. Turnaround saves both `turnaround.mp4` (from SaveVideo) and PNG frames (from PreviewImage).
        {
            let mut st = state.lock().unwrap();
            st.outputs = json!({
                "video": {
                    "images": [{"filename": "orbit.mp4", "subfolder": "", "type": "output"}],
                    "animated": [true]
                },
                "picture": {
                    "images": [{"filename": "frame0.png", "subfolder": "", "type": "temp"}]
                }
            });
        }
        let ta = jobs.create_turnaround(pic_id, 8, false, false).unwrap();
        let claimed_ta = jobs.next_turnaround_step1().unwrap().unwrap();
        assert_eq!(claimed_ta.id, ta.id);
        worker.run_turnaround_step1(claimed_ta, &mut memory).await;
        let done_ta = jobs.turnaround(ta.id).unwrap().unwrap();
        assert_eq!(done_ta.state, "done", "error={:?}", done_ta.error);
        assert_eq!(done_ta.video_file.as_deref(), Some("turnaround.mp4"));
        assert_eq!(jobs.turnaround_video(ta.id).unwrap(), mp4_bytes);
        assert_eq!(done_ta.frames.len(), 1);
    }

    #[tokio::test]
    async fn deleting_model_while_running_aborts_and_leaves_no_zombie_files() {
        let state = Arc::new(Mutex::new(MockComfyState {
            mode: MockMode::HoldRunning,
            prompts_submitted: 0,
            history_calls: 0,
            stopped: Vec::new(),
            viewed: Vec::new(),
            uploads: HashMap::new(),
            running: None,
            outputs: json!({}),
            artifacts: HashMap::new(),
        }));
        let base = start_mock_comfy(state.clone()).await;
        let (_dir, jobs, worker, pic_id) = test_worker(&base);

        let created = jobs
            .create_generated_model_3d(&crate::models3d::NewGenerated {
                name: "Deleted Mid-Run",
                reading: "",
                character_id: None,
                source_picture: Some(pic_id),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            })
            .expect("create");
        let claimed = jobs.next_model_3d_meshing().unwrap().unwrap();

        let jobs_del = jobs.clone();
        let state_del = state.clone();
        let model_id = created.id;
        let deleter = tokio::spawn(async move {
            for _ in 0..50 {
                if state_del.lock().unwrap().prompts_submitted > 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            jobs_del.delete_model_3d(model_id).expect("delete model");
        });

        let mut memory = Memory::default();
        tokio::time::timeout(
            Duration::from_secs(5),
            worker.run_model_3d_meshing(claimed, &mut memory),
        )
        .await
        .expect("meshing aborts promptly on delete");
        deleter.await.expect("deleter joined");

        assert!(jobs.model_3d(model_id).unwrap().is_none());
        assert!(
            !jobs.model3d_dir(model_id).exists(),
            "no zombie directory recreated for deleted model"
        );
        // Even calling finish_model_3d_meshing directly after deletion refuses to create files.
        assert!(matches!(
            jobs.finish_model_3d_meshing(model_id, b"glTF", Some(b"webp")),
            Err(crate::store::Refused::NotFound(_))
        ));
        assert!(
            !jobs.model3d_dir(model_id).exists(),
            "finish_model_3d_meshing must not recreate deleted directory"
        );

        let st = state.lock().unwrap();
        assert!(
            !st.stopped.is_empty(),
            "ComfyUI was told to stop the prompt"
        );
        for bytes in st.uploads.values() {
            assert_eq!(
                bytes.as_slice(),
                picture::blank().as_slice(),
                "uploaded input image cleaned up after cancellation"
            );
        }
    }

    #[test]
    fn control_aspect_mismatch_flags_divergent_ratios_and_allows_close_ones() {
        assert!(!control_aspect_mismatch((1024, 1024), (1024, 1024)));
        assert!(!control_aspect_mismatch((832, 1216), (1024, 1536)));
        assert!(!control_aspect_mismatch((0, 1024), (1024, 1024)));
        // 1:1 vs 2:3 -> ratio diff 1.5 > 1.25
        assert!(control_aspect_mismatch((1024, 1024), (832, 1216)));
        // 16:9 vs 2:3 -> ratio diff ~2.6 > 1.25
        assert!(control_aspect_mismatch((1344, 768), (832, 1216)));
    }
}
