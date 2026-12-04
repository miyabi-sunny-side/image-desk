mod logging;
mod port;

use std::{
    ffi::OsString,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use image_desk::{
    Desk, catalog,
    cli::{self, Cli},
    comfyui::ComfyUi,
    config, db,
    jobs::{self, Jobs},
    loras::Loras,
    switches,
    tags::{Tags, pins},
    worker::Worker,
};
use image_desk_paths::{self as paths, System};
use tokio::net::TcpListener;
use tracing::info;

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (config, state) = match cli::parse(&args) {
        Ok(Cli::Serve { config, state }) => (config, state),
        Ok(Cli::Version) => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Cli::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("image-desk: {error}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    logging::init();
    match serve(config, state).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("image-desk: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Reads the environment and the settings, opens the state, and serves until a stop signal.
async fn serve(config: Option<PathBuf>, state: Option<PathBuf>) -> Result<(), String> {
    let port = port::from_env()?;
    let host = port::host_from_env()?;
    let switches = switches::read(|key| std::env::var_os(key))?;
    let video_desk = switches::video_desk(|key| std::env::var_os(key))?
        .map(|address| image_desk::video_desk::VideoDesk::new(&address))
        .transpose()?;
    let system = System::this();
    let (config_path, named) = match config {
        Some(path) => (path, true),
        None => (
            paths::config(system, |key| std::env::var_os(key))
                .ok_or("no settings directory is known here: give --config FILE")?,
            false,
        ),
    };
    let config = config::load(&config_path, named)?;
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|error| format!("the HTTP client: {error}"))?;
    let folder = config_path.parent().unwrap_or_else(|| Path::new(""));
    let catalog = catalog::load(&catalog::sources(&config.catalogs, folder), &http).await?;
    let state = match state {
        Some(dir) => dir,
        None => paths::state(system, |key| std::env::var_os(key))
            .ok_or("no state directory is known here: give --state DIR")?,
    };
    let pins = match &config.tag_sources {
        Some(file) => pins::load(&folder.join(file))?,
        None => pins::parse(pins::BUILT_IN)
            .map_err(|error| format!("the built-in tag sources: {error}"))?,
    };
    let jobs = open_state(&state)?;
    let tags = Tags::new(
        db::open(&state.join(db::FILE))?,
        &state,
        pins,
        switches.restricted_categories,
    )?;
    // a folder named relative to the settings is in the folder of the settings
    let models = config.comfyui_models.as_ref().map(|path| folder.join(path));
    let loras = Loras::new(
        db::open(&state.join(db::FILE))?,
        models.clone(),
        switches.restricted_categories,
    )?;
    info!(
        config = %config_path.display(),
        state = %state.display(),
        video_desk = switches.video_desk,
        restricted_categories = switches.restricted_categories,
        comfyui = %config.comfyui,
        manage_models = config.manage_models,
        comfyui_models = ?models,
        models = catalog.models.len(),
        catalogs = 1 + config.catalogs.len(),
        "the desk is open"
    );
    let desk = Desk {
        switches,
        catalog: Arc::new(catalog),
        comfyui: ComfyUi::new(&config.comfyui, http),
        jobs,
        tags,
        loras,
        converter: config
            .llm
            .as_ref()
            .map(image_desk::convert::Converter::new)
            .transpose()?,
        video_desk,
        names: image_desk::guard::Names::here(&config.hosts),
    };
    let fetches = tokio::spawn(desk.loras.clone().work());
    let worker = tokio::spawn(
        Worker {
            jobs: desk.jobs.clone(),
            comfyui: desk.comfyui.clone(),
            catalog: desk.catalog.clone(),
            manage_models: config.manage_models,
        }
        .work(),
    );

    let bind_addr = SocketAddr::new(host, port);
    let listener = TcpListener::bind(bind_addr)
        .await
        .map_err(|error| format!("{bind_addr}: {error}"))?;
    info!(%bind_addr, "server listening");

    let desk_jobs = desk.jobs.clone();
    axum::serve(listener, image_desk::app(desk))
        .with_graceful_shutdown(shutdown_signal(desk_jobs))
        .await
        .map_err(|error| error.to_string())?;

    // the job being drawn, and the LoRA being fetched, are taken up again at the next start
    worker.abort();
    fetches.abort();
    info!("server stopped");
    Ok(())
}

/// Makes the state directory if it is not there, and opens the database and the pictures in it.
fn open_state(state: &Path) -> Result<Jobs, String> {
    std::fs::create_dir_all(state).map_err(|error| format!("{}: {error}", state.display()))?;
    let database = db::open(&state.join(db::FILE))?;
    Jobs::new(database, &state.join(jobs::PICTURES))
}

/// Waits for a stop signal, and then has the requests that wait for a change of `jobs` answer.
async fn shutdown_signal(jobs: Jobs) {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to install Ctrl-C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }

    info!("shutdown signal received");
    jobs.close();
}
