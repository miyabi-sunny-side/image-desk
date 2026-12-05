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

    /// Submits `graph` under `prompt`, polls until completion/failure/cancellation, and returns
    /// the raw ComfyUI history `outputs` object plus any preview pictures.
    async fn execute_aux_graph(
        &self,
        graph: &serde_json::Value,
        prompt: &str,
        still_active: impl Fn() -> bool,
    ) -> Result<(Vec<comfyui::Picture>, serde_json::Value), String> {
        if let Err(err) = self.comfyui.submit(graph, prompt).await {
            return Err(format!("{err:?}"));
        }
        loop {
            if !still_active() {
                let _ = self.comfyui.stop(prompt).await;
                self.forget_when_ended(prompt.to_owned());
                return Err("cancelled".into());
            }
            self.jobs.pause(comfyui::LOOK).await;
            match self.comfyui.look(prompt).await {
                Ok(Progress::Working | Progress::Unknown) => {}
                Ok(Progress::Done(pics)) => {
                    let entry = self
                        .comfyui
                        .history_entry(prompt)
                        .await
                        .ok()
                        .flatten()
                        .unwrap_or_default();
                    let _ = self.comfyui.forget(prompt).await;
                    return Ok((pics, entry["outputs"].clone()));
                }
                Ok(Progress::Failed(why)) => {
                    let _ = self.comfyui.forget(prompt).await;
                    return Err(why);
                }
                Err(why) => return Err(why),
            }
        }
    }

    /// Executes a SAM 3D Body pose extraction job and stores the resulting `PoseDocument`.
    async fn run_pose_extraction(&self, job: crate::poses::PoseExtraction, memory: &mut Memory) {
        let result: Result<i64, String> = async {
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
                .upload(&png, memory)
                .await
                .map_err(|step| format!("{step:?}"))?;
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
            let (pics, outputs) = self.execute_aux_graph(&graph, &prompt, || true).await?;
            let raw_skeleton = self.fetch_skeleton_json(&outputs).await?;
            let pose_doc = crate::poses::sam3d_to_pose_doc(&raw_skeleton)?;
            let preview_image = if let Some(first) = pics.first()
                && let Ok(Some(bytes)) = self.comfyui.picture(first).await
                && let Ok(imported) = picture::imported(&bytes)
            {
                self.jobs.add_control_image(&imported).ok().map(|c| c.id)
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
        match result {
            Ok(pose_id) => {
                let _ = self.jobs.finish_pose_extraction(job.id, pose_id);
            }
            Err(why) => {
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
        let result: Result<(Option<String>, Vec<Vec<u8>>), String> = async {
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
                .upload(&png, memory)
                .await
                .map_err(|step| format!("{step:?}"))?;
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::turnaround_360(
                &self.catalog,
                tool,
                &uploaded,
                ta.frame_count,
                cutout_tool,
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
            let (pics, _outputs) = self
                .execute_aux_graph(&graph, &prompt, || {
                    self.jobs
                        .turnaround(ta.id)
                        .ok()
                        .flatten()
                        .is_some_and(|t| t.state == "running")
                })
                .await?;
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
                return Err("turnaround produced no frames".into());
            }
            Ok((None, frames))
        }
        .await;
        match result {
            Ok((video, frames)) => {
                let _ = self
                    .jobs
                    .finish_turnaround_step1(ta.id, video.as_deref(), &frames);
            }
            Err(why) if why == "cancelled" => {}
            Err(why) => {
                let _ = self.jobs.fail_turnaround_step1(ta.id, &why);
            }
        }
    }

    /// Executes Step 2 of a turnaround job (VGGT multiview camera, depth, and 3D pointcloud).
    async fn run_turnaround_vggt(&self, ta: crate::turnarounds::Turnaround, memory: &mut Memory) {
        type VggtOutput = (Option<Vec<u8>>, Option<Vec<u8>>, Vec<Vec<u8>>);
        let result: Result<VggtOutput, String> = async {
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
                    .upload(&bytes, memory)
                    .await
                    .map_err(|step| format!("{step:?}"))?;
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
        match result {
            Ok((cameras, pointcloud, depth_maps)) => {
                let _ = self.jobs.finish_turnaround_vggt(
                    ta.id,
                    cameras.as_deref(),
                    pointcloud.as_deref(),
                    &depth_maps,
                );
            }
            Err(why) if why == "cancelled" => {}
            Err(why) => {
                let _ = self.jobs.fail_turnaround_vggt(ta.id, &why);
            }
        }
    }

    async fn fetch_named_artifact(
        &self,
        outputs: &serde_json::Value,
        ext: &str,
    ) -> Option<Vec<u8>> {
        for node_out in outputs.as_object()?.values() {
            for key in ["files", "pointcloud", "cameras", "text"] {
                if let Some(arr) = node_out.get(key).and_then(serde_json::Value::as_array) {
                    for item in arr {
                        if let Some(filename) =
                            item.get("filename").and_then(serde_json::Value::as_str)
                            && filename.to_ascii_lowercase().ends_with(ext)
                        {
                            let pic = comfyui::Picture {
                                filename: filename.to_owned(),
                                subfolder: item
                                    .get("subfolder")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or_default()
                                    .to_owned(),
                                kind: item
                                    .get("type")
                                    .and_then(serde_json::Value::as_str)
                                    .unwrap_or("output")
                                    .to_owned(),
                            };
                            if let Ok(Some(bytes)) = self.comfyui.picture(&pic).await {
                                return Some(bytes);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    async fn upload_model_3d_inputs(
        &self,
        model: &crate::models3d::Model3d,
        memory: &mut Memory,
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
                let name = self
                    .upload(&bytes, memory)
                    .await
                    .map_err(|step| format!("{step:?}"))?;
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
            let name = self
                .upload(&png, memory)
                .await
                .map_err(|step| format!("{step:?}"))?;
            uploaded.push(name);
            Ok((uploaded, None, preview_webp))
        } else {
            Err("3D model has neither source_picture nor source_turnaround".into())
        }
    }

    /// Executes Step 1 of 3D model generation (`TRELLIS.2` or `Hunyuan3D`): produces `raw.glb`
    /// and transitions to `rigging` (or `ready` if `rig_backend == "none"`).
    async fn run_model_3d_meshing(&self, model: crate::models3d::Model3d, memory: &mut Memory) {
        let result: Result<(Vec<u8>, Option<Vec<u8>>), String> = async {
            let kind = match model.mesh_backend.as_str() {
                "trellis2" => image_desk_catalog::ToolKind::Trellis2,
                "hunyuan3d" => image_desk_catalog::ToolKind::Hunyuan3d,
                other => return Err(format!("unsupported mesh_backend `{other}`")),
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
            let (uploaded, cameras_json, preview_webp) =
                self.upload_model_3d_inputs(&model, memory).await?;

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
            let (_pics, outputs) = self.execute_aux_graph(&graph, &prompt, || true).await?;
            let glb = self
                .fetch_named_artifact(&outputs, ".glb")
                .await
                .ok_or_else(|| "mesh generation produced no .glb artifact".to_owned())?;
            Ok((glb, preview_webp))
        }
        .await;
        match result {
            Ok((raw_glb, preview_webp)) => {
                let _ =
                    self.jobs
                        .finish_model_3d_meshing(model.id, &raw_glb, preview_webp.as_deref());
            }
            Err(why) => {
                let _ = self.jobs.fail_model_3d(model.id, &why);
            }
        }
    }

    /// Executes Step 2 of 3D model generation (`UniRig` or `Make-It-Animatable`): loads the
    /// saved `raw.glb`, runs auto-rigging, and writes `rigged.<ext>`. Preserves `raw.glb` on
    /// failure so the user can retry with another backend.
    async fn run_model_3d_rigging(&self, model: crate::models3d::Model3d, memory: &mut Memory) {
        let result: Result<(&'static str, Vec<u8>), String> = async {
            let (kind, out_ext, dot_ext) = match model.rig_backend.as_str() {
                "unirig" => (image_desk_catalog::ToolKind::UniRig, "fbx", ".fbx"),
                "make-it-animatable" => (
                    image_desk_catalog::ToolKind::MakeItAnimatable,
                    "glb",
                    ".glb",
                ),
                other => return Err(format!("unsupported rig_backend `{other}`")),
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
            if !raw_path.exists() {
                return Err("raw.glb is missing".into());
            }
            let listed = |p: &str| installed.name(p).map(str::to_owned);
            let graph = graph::rig_3d(&self.catalog, tool, &raw_path.to_string_lossy(), &listed)?;
            self.prepare_holds(
                crate::orders::Holds::Tool(image_desk_catalog::Operation::Rig3d),
                memory,
            )
            .await?;
            let prompt = comfyui::prompt_id(queue::prompt_bits(
                self.jobs.instance() ^ 0x3D00_0002,
                model.id,
            ));
            let (_pics, outputs) = self.execute_aux_graph(&graph, &prompt, || true).await?;
            let rigged = self
                .fetch_named_artifact(&outputs, dot_ext)
                .await
                .or(self.fetch_named_artifact(&outputs, ".glb").await)
                .ok_or_else(|| format!("auto-rigging produced no {dot_ext} artifact"))?;
            Ok((out_ext, rigged))
        }
        .await;
        match result {
            Ok((format, bytes)) => {
                let _ = self.jobs.finish_model_3d_rigging(model.id, format, &bytes);
            }
            Err(why) => {
                let _ = self.jobs.fail_model_3d(model.id, &why);
            }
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
