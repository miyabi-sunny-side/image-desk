//! The worker of the desk: it draws the jobs one after another, each by giving its graph to
//! `ComfyUI` and waiting for its picture, as [`queue`] decides. A job it was drawing when the
//! desk stopped is taken up again first: its picture is taken from `ComfyUI` when it was made
//! meanwhile, and it is given again when `ComfyUI` has none of it.
use image_desk_catalog::Catalog;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::comfyui::{self, ComfyUi, Installed};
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
/// named by the SHA-256 of its PNG: the same picture is one file, however often it is drawn
/// from.
pub const UPLOADS: &str = "image-desk";

/// What the worker works with.
#[derive(Debug, Clone)]
pub struct Worker {
    pub jobs: Jobs,
    pub comfyui: ComfyUi,
    pub catalog: Arc<Catalog>,
    /// Whether the desk has `ComfyUI` let go of its models when the family changes.
    pub manage_models: bool,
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
            match self.jobs.next() {
                Ok(Some(job)) => self.draw(job, &mut memory).await,
                Ok(None) => self.jobs.woken().await,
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
        // what was known lately, unless it lacks a file: a LoRA fetched since, or of a folder
        // not asked of then
        let known = memory.files.take().filter(|(of, since, installed)| {
            *of == model.id
                && since.elapsed() < KNOWN
                && recipe.missing(model, |path| installed.has(path)).is_empty()
        });
        let (since, installed) = if let Some((_, since, installed)) = known {
            (since, installed)
        } else {
            let installed = self
                .comfyui
                .installed(recipe.files(model))
                .await
                .map_err(Step::Unavailable)?;
            (Instant::now(), installed)
        };
        let missing = recipe.missing(model, |path| installed.has(path));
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
        let order = Order {
            positive: &recipe.sent.positive,
            negative: &recipe.sent.negative,
            seed: job.seed,
            settings: &recipe.settings,
            gacha: recipe.gacha,
            loras: &loras,
        };
        let listed = |path: &str| installed.name(path).map(str::to_owned);
        let graph = if let Some(strength) = recipe.strength {
            let pictures = self.uploaded(&recipe.inputs, memory).await?;
            let mask = self
                .jobs
                .mask(job.order)
                .map_err(|error| Step::Fail(format!("the mask cannot be read: {error:?}")))?;
            let mask = self.upload(&mask, memory).await?;
            let picture = pictures
                .first()
                .ok_or_else(|| Step::Fail("an inpaint of no picture".into()))?;
            graph::inpaint(
                &self.catalog,
                model,
                &order,
                picture,
                &mask,
                strength,
                &listed,
            )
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
        use sha2::Digest as _;
        let name = format!("{}.png", crate::fetch::hex(&sha2::Sha256::digest(png)));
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
        let kept = match (job.recipe.strength, job.recipe.tool) {
            // an inpaint keeps what its mask does not paint as it was, to the bit
            (Some(_), _) => self.kept_outside(job, bytes),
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
