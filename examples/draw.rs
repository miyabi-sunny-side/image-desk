//! Draws a quick draft and the finished picture of one seed with a model of the catalogs, on a
//! real ComfyUI, and tells how long each took. It tries the adapters out by hand; the desk
//! itself does not use it.
//!
//! ```sh
//! cargo run --example draw -- --comfyui http://127.0.0.1:8188 --model anima-turbo-v1.2 \
//!     --seed 42 --prompt "a girl standing in a field of flowers, blue sky" --out /tmp/anima
//! ```
//!
//! writes `/tmp/anima-gacha.png` and `/tmp/anima-final.png`. `--warm` first draws both of
//! another seed, so that the timed pictures are drawn with the model loaded; `--free` asks
//! ComfyUI to let go of its models at the end; `--stop-after SECONDS` stops the finished
//! picture that long after it was queued, and tells how it ended; `--cut 0.25` cuts the draft
//! otherwise than the catalog says, and `--vae` decodes it by the VAE of the model rather than
//! a tiny autoencoder, to compare.
use image_desk::{
    catalog,
    comfyui::{self, ComfyUi},
    graph::{self, Order, PICTURE, Pass},
};
use image_desk_catalog::{Gacha, Role, Settings};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "\
usage: draw --model ID --prompt TEXT --out PREFIX [--negative TEXT] [--seed N]
            [--width W --height H] [--comfyui URL] [--catalog FILE]... [--pass gacha|final|both]
            [--cut SHARE] [--vae] [--warm] [--free] [--stop-after SECONDS]";

struct Args {
    comfyui: String,
    catalogs: Vec<String>,
    model: String,
    prompt: String,
    negative: String,
    seed: u64,
    size: Option<(u32, u32)>,
    out: String,
    passes: Vec<Pass>,
    warm: bool,
    free: bool,
    stop_after: Option<Duration>,
    gacha: Option<Gacha>,
    vae: bool,
}

fn args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut comfyui = "http://127.0.0.1:8188".to_owned();
    let (mut catalogs, mut model, mut prompt, mut negative) =
        (Vec::new(), None, None, String::new());
    let (mut seed, mut width, mut height, mut out) = (1, None, None, None);
    let (mut passes, mut warm, mut free, mut stop_after) =
        (vec![Pass::Gacha, Pass::Final], false, false, None);
    let (mut gacha, mut vae) = (None, false);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--comfyui" => comfyui = value()?,
            "--catalog" => catalogs.push(value()?),
            "--model" => model = Some(value()?),
            "--prompt" => prompt = Some(value()?),
            "--negative" => negative = value()?,
            "--seed" => seed = number(&arg, &value()?)?,
            "--width" => width = Some(number(&arg, &value()?)?),
            "--height" => height = Some(number(&arg, &value()?)?),
            "--out" => out = Some(value()?),
            "--pass" => {
                passes = match value()?.as_str() {
                    "gacha" => vec![Pass::Gacha],
                    "final" => vec![Pass::Final],
                    "both" => vec![Pass::Gacha, Pass::Final],
                    other => return Err(format!("--pass {other}: gacha, final or both")),
                }
            }
            "--cut" => {
                gacha = Some(Gacha {
                    cut: number(&arg, &value()?)?,
                });
            }
            "--vae" => vae = true,
            "--warm" => warm = true,
            "--free" => free = true,
            "--stop-after" => stop_after = Some(Duration::from_secs(number(&arg, &value()?)?)),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let size = match (width, height) {
        (Some(width), Some(height)) => Some((width, height)),
        (None, None) => None,
        _ => return Err("--width and --height go together".into()),
    };
    Ok(Args {
        comfyui,
        catalogs,
        model: model.ok_or("--model is needed")?,
        prompt: prompt.ok_or("--prompt is needed")?,
        negative,
        seed,
        size,
        out: out.ok_or("--out is needed")?,
        passes,
        warm,
        free,
        stop_after,
        gacha,
        vae,
    })
}

/// `text`, the value of `arg`, as a number.
fn number<T: std::str::FromStr>(arg: &str, text: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{arg}: {text} is no number of the kind it takes"))
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    match run().await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("draw: {error}\n\n{USAGE}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), String> {
    let args = args()?;
    let http = reqwest::Client::new();
    let sources = catalog::sources(
        &args.catalogs,
        &std::env::current_dir().map_err(|e| e.to_string())?,
    );
    let catalog = catalog::load(&sources, &http).await?;
    let model = catalog
        .model(&args.model)
        .ok_or_else(|| format!("no model {} in the catalogs", args.model))?;
    let comfyui = ComfyUi::new(&args.comfyui, http);
    let installed = comfyui
        .installed(model.files.iter().map(|file| file.path.as_str()))
        .await?;
    let missing = model.missing(|path| installed.has(path));
    if !missing.is_empty() {
        return Err(format!("ComfyUI does not have {}", missing.join(", ")));
    }
    let (width, height) = args
        .size
        .unwrap_or((model.recommended.width, model.recommended.height));
    let settings = Settings {
        width,
        height,
        ..model.recommended.clone()
    };
    let listed = |path: &str| {
        let tiny = catalog
            .file(path)
            .is_some_and(|file| file.role == Role::Taesd);
        if args.vae && tiny {
            return None;
        }
        installed.name(path).map(str::to_owned)
    };
    let draw = |seed: u64, pass: Pass| {
        let order = Order {
            positive: &args.prompt,
            negative: &args.negative,
            seed,
            settings: &settings,
            gacha: args.gacha.or(model.gacha),
            loras: &[],
            controlnets: &[],
            edit_options: image_desk::orders::EditOptions::default(),
        };
        graph::graph(&catalog, model, &order, pass, &listed)
    };

    if args.warm {
        for &pass in &args.passes {
            let started = Instant::now();
            let (_, shown) = picture(&comfyui, &draw(args.seed.wrapping_add(1), pass)?).await?;
            println!(
                "warm {pass:?}: {:.2} s, shown as {shown}",
                started.elapsed().as_secs_f64()
            );
        }
    }
    for &pass in &args.passes {
        let graph = draw(args.seed, pass)?;
        if pass == Pass::Final
            && let Some(after) = args.stop_after
        {
            return stop(&comfyui, &graph, after).await;
        }
        let decoder = graph["tiny-vae"]["inputs"]["vae_name"]
            .as_str()
            .map_or("the VAE of the model".to_owned(), |tiny| {
                format!("tiny autoencoder {tiny}")
            });
        let steps = &graph["sigmas"]["inputs"]["steps"];
        let schedule = match &graph["cut"]["inputs"]["step"] {
            serde_json::Value::Null => format!("{steps} steps"),
            cut => format!("{cut} of {steps} steps"),
        };
        let started = Instant::now();
        let (bytes, shown) = picture(&comfyui, &graph).await?;
        let took = started.elapsed().as_secs_f64();
        let name = match pass {
            Pass::Gacha => "gacha",
            Pass::Final => "final",
        };
        let file = format!("{}-{name}.png", args.out);
        std::fs::write(&file, bytes).map_err(|e| format!("{file}: {e}"))?;
        println!(
            "{pass:?}: {took:.2} s, {schedule}, decoded by {decoder}, {width}x{height}, seed {}, shown as {shown} -> {file}",
            args.seed
        );
    }
    if args.free {
        comfyui.free().await?;
        println!("asked ComfyUI to let go of its models");
    }
    Ok(())
}

/// A prompt id of its own: of the moment, and of this process.
fn id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    comfyui::prompt_id(now.as_nanos() ^ (u128::from(std::process::id()) << 96))
}

/// Draws `graph` and answers with the bytes of its picture, and where ComfyUI keeps it.
async fn picture(
    comfyui: &ComfyUi,
    graph: &serde_json::Value,
) -> Result<(Vec<u8>, String), String> {
    let id = comfyui
        .submit(graph, &id())
        .await
        .map_err(|unsent| format!("{unsent:?}"))?;
    let pictures = comfyui.made(&id).await?;
    let picture = pictures
        .first()
        .ok_or_else(|| format!("prompt {id} showed no picture at {PICTURE}"))?;
    let kept = [&picture.kind, &picture.subfolder, &picture.filename]
        .iter()
        .filter(|part| !part.is_empty())
        .map(|part| part.as_str())
        .collect::<Vec<_>>()
        .join("/");
    let bytes = comfyui
        .picture(picture)
        .await?
        .ok_or_else(|| format!("ComfyUI no longer has {kept}"))?;
    Ok((bytes, kept))
}

/// Queues `graph`, stops it `after` it was queued, and tells how it ended.
async fn stop(comfyui: &ComfyUi, graph: &serde_json::Value, after: Duration) -> Result<(), String> {
    let id = comfyui
        .submit(graph, &id())
        .await
        .map_err(|unsent| format!("{unsent:?}"))?;
    tokio::time::sleep(after).await;
    let before = comfyui.look(&id).await?;
    comfyui.stop(&id).await?;
    let started = Instant::now();
    let ended = comfyui.made(&id).await;
    println!(
        "stopped prompt {id} after {} s ({before:?} then); it ended {:.2} s later: {ended:?}",
        after.as_secs(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}
