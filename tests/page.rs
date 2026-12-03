//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what overflows, and the colours the theme resolves
//! to. The rest of the page is tested in jsdom (client/src/**/*.test.ts).
//!
//! One browser and one server: the tests run one after another, in the order they are
//! written, each on a page of no state in a window of 1280 by 720 in the light. `cargo test
//! --test page -- <words>` runs the tests whose titles hold any of the words; `--skip <words>`
//! leaves those out.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Instant};

use browser::Page;
use server::Server;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/comfyui.rs"]
mod comfyui;
#[path = "support/listing.rs"]
mod listing;
#[path = "support/server.rs"]
mod server;

type Run = Pin<Box<dyn Future<Output = ()> + Send>>;
/// A test: its title, and what it does on the page of the server.
type Test = (&'static str, fn(Arc<Page>, Arc<Server>) -> Run);

macro_rules! test {
    ($title:literal, $test:ident) => {
        ($title, |page, server| Box::pin($test(page, server)))
    };
}

/// The tests, in the order they run.
const TESTS: &[Test] = &[
    test!(
        "the header and the model list span four windows in the dark and the light, and the page stays within them",
        header_in_the_windows
    ),
    test!(
        "the menu hangs from its button, and the theme chosen outlasts a reload",
        menu_and_theme
    ),
];

/// The background of the page in each theme (DESIGN.md, Colors).
const SUMI: &str = "rgb(25, 25, 25)";
const KINARI: &str = "rgb(250, 246, 239)";

// ---- the tests ----

/// Opens the page and waits until the server has told it what it is and which models it has.
async fn open(page: &Page, server: &Server) {
    page.open(&server.url("/")).await;
    page.until(
        "the desk answers the page with its models",
        "return document.querySelector('main')?.dataset.state === 'ready' \
            && document.querySelector('section.models')?.dataset.state === 'ready';",
        Value::Null,
    )
    .await;
}

/// Where the header and its controls lie, how wide the page is, and its background.
const HEADER_JS: &str = "
const box = (selector) => document.querySelector(selector).getBoundingClientRect();
const header = box('header');
const title = box('header .title');
const menu = box('header .icon-btn');
const column = box('main');
const picker = box('main select');
return {
  pageWidth: document.documentElement.scrollWidth,
  header: [header.top, header.width, header.height],
  titleLeft: title.left,
  menu: [innerWidth - menu.right, menu.width, menu.height],
  controls: document.querySelectorAll('header a, header button').length,
  background: getComputedStyle(document.body).backgroundColor,
  picker: [picker.left - column.left, column.right - picker.right, picker.height],
};";

async fn header_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1440, 900), (1280, 720), (375, 812), (320, 640)] {
        for (theme, background) in [("dark", SUMI), ("light", KINARI)] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open(&page, &server).await;
            let at = page.js(HEADER_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            assert_eq!(
                at["header"],
                json!([0, width, 48]),
                "{look}: the header is not 48px high across the top: {at}"
            );
            assert_eq!(
                at["titleLeft"], 12,
                "{look}: the name is not 12px from the left: {at}"
            );
            assert_eq!(
                at["menu"],
                json!([12, 36, 36]),
                "{look}: the menu button is not 36px, 12px from the right: {at}"
            );
            assert_eq!(
                at["controls"], 2,
                "{look}: the header holds more than the name and the menu: {at}"
            );
            assert_eq!(
                at["background"], background,
                "{look}: the background is not the theme's: {at}"
            );
            let picker: Vec<f64> = at["picker"]
                .as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_f64().unwrap())
                .collect();
            assert!(
                (picker[0] - 12.0).abs() <= 1.0 && (picker[1] - 12.0).abs() <= 1.0,
                "{look}: the model list does not span the column within its 12px sides: {at}"
            );
            assert!(
                picker[2] >= 44.0,
                "{look}: the model list is lower than 44px: {at}"
            );
        }
    }
}

/// Clicks the element of `selector` whose text is `text`.
async fn click(page: &Page, selector: &str, text: &str) {
    page.until(
        &format!("{selector} {text:?} is there to click"),
        "const [selector, text] = arguments; \
         const found = [...document.querySelectorAll(selector)] \
             .find((element) => element.textContent.trim() === text); \
         found?.click(); \
         return found !== undefined;",
        json!([selector, text]),
    )
    .await;
}

async fn background(page: &Page) -> Value {
    page.js(
        "return getComputedStyle(document.body).backgroundColor;",
        Value::Null,
    )
    .await
}

/// Where the menu lies against its button and the header, and the theme dialog in the window.
const MENU_JS: &str = "
const box = (selector) => document.querySelector(selector).getBoundingClientRect();
const header = box('header');
const button = box('header .icon-btn');
const menu = box('nav.menu');
return {
  pageWidth: document.documentElement.scrollWidth,
  belowHeader: menu.top - header.bottom,
  rightOfButton: menu.right - button.right,
  width: menu.width,
};";
const DIALOG_JS: &str = "
const dialog = document.querySelector('[role=dialog]').getBoundingClientRect();
return {
  pageWidth: document.documentElement.scrollWidth,
  sides: [dialog.left, innerWidth - dialog.right],
  inside: dialog.top >= 0 && dialog.bottom <= innerHeight,
};";

async fn menu_and_theme(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (320, 640)] {
        let look = format!("{width}x{height}");
        page.look("dark", width, height).await;
        open(&page, &server).await;
        page.js(
            "document.querySelector('header .icon-btn').click();",
            Value::Null,
        )
        .await;
        page.until(
            "the menu opens",
            "return document.querySelector('nav.menu');",
            Value::Null,
        )
        .await;
        let at = page.js(MENU_JS, Value::Null).await;
        assert_eq!(
            at["pageWidth"], width,
            "{look}: the menu widens the page: {at}"
        );
        for edge in ["belowHeader", "rightOfButton"] {
            assert!(
                at[edge].as_f64().unwrap().abs() <= 1.0,
                "{look}: the menu is off its place ({edge}): {at}"
            );
        }
        assert!(
            at["width"].as_f64().unwrap() >= 180.0,
            "{look}: the menu is narrower than 180px: {at}"
        );

        click(&page, "nav.menu button", "テーマ設定").await;
        let at = page.js(DIALOG_JS, Value::Null).await;
        assert_eq!(
            at["pageWidth"], width,
            "{look}: the dialog widens the page: {at}"
        );
        let sides = &at["sides"];
        assert!(
            (sides[0].as_f64().unwrap() - sides[1].as_f64().unwrap()).abs() <= 1.0
                && sides[0].as_f64().unwrap() >= 16.0,
            "{look}: the dialog is not in the middle with room on both sides: {at}"
        );
        assert_eq!(
            at["inside"], true,
            "{look}: the dialog leaves the window: {at}"
        );
    }

    // the system prefers the dark; the light chosen holds, also once the page is opened again
    assert_eq!(background(&page).await, SUMI, "the page is not dark first");
    click(&page, "[role=radio]", "ライト").await;
    assert_eq!(
        background(&page).await,
        KINARI,
        "the light chosen is not shown"
    );
    open(&page, &server).await;
    assert_eq!(
        background(&page).await,
        KINARI,
        "the light chosen is lost on a reload"
    );
    page.js(
        "document.querySelector('header .icon-btn').click();",
        Value::Null,
    )
    .await;
    click(&page, "nav.menu button", "テーマ設定").await;
    click(&page, "[role=radio]", "自動").await;
    assert_eq!(
        background(&page).await,
        SUMI,
        "back to the system's choice, the page is not dark"
    );
}

// ---- running them ----

/// Which tests a run takes, as `cargo test` passes its words on: titles that hold any of the
/// words (all, when there are none), and none that hold a word after `--skip`; with
/// `--exact`, a word is a whole title. Other options are left alone.
fn chosen(args: &[String]) -> impl Fn(&str) -> bool {
    let mut words = Vec::new();
    let mut skipped = Vec::new();
    let mut exact = false;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--skip" => skipped.extend(args.next().cloned()),
            "--exact" => exact = true,
            option if option.starts_with('-') => {}
            word => words.push(word.to_owned()),
        }
    }
    move |title: &str| {
        let holds = |word: &String| {
            if exact {
                title == word
            } else {
                title.contains(word.as_str())
            }
        };
        (words.is_empty() || words.iter().any(holds)) && !skipped.iter().any(holds)
    }
}

/// What a panic said.
fn said(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|&said| said.to_owned()))
        .unwrap_or_default()
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen = chosen(&args);
    let tests: Vec<&Test> = TESTS.iter().filter(|test| chosen(test.0)).collect();
    if args.iter().any(|arg| arg == "--list") {
        for (title, _) in &tests {
            println!("{title}: test");
        }
        return std::process::ExitCode::SUCCESS;
    }
    println!("\nrunning {} tests", tests.len());
    if tests.is_empty() {
        return std::process::ExitCode::SUCCESS;
    }
    let began = Instant::now();
    let home = tempfile::tempdir().unwrap();
    // a ComfyUI that has the files of the Anima models of the built-in catalog and no others
    let comfyui = comfyui::start(
        &[
            (
                "UNETLoader",
                "unet_name",
                &[
                    "anima-turbo-v1.2.safetensors",
                    "anima-aesthetic-v1.1.safetensors",
                ],
            ),
            ("CLIPLoader", "clip_name", &["qwen_3_06b_base.safetensors"]),
            ("VAELoader", "vae_name", &["qwen_image_vae.safetensors"]),
        ],
        &[],
    )
    .await;
    let settings = home.path().join("settings.yaml");
    std::fs::write(&settings, format!("comfyui: {comfyui}\n")).unwrap();
    let server = Arc::new(Server::start(home.path(), |command| {
        command.arg("--config").arg(&settings);
    }));
    let page = Arc::new(Page::start().await);
    let mut failed = Vec::new();
    for (title, test) in &tests {
        // each test begins on a page of no state, in a window of 1280 by 720 in the light
        page.open(&server.url("/healthz")).await;
        page.js("localStorage.clear(); sessionStorage.clear();", Value::Null)
            .await;
        page.look("light", 1280, 720).await;
        let began = Instant::now();
        let ran = tokio::spawn(test(page.clone(), server.clone())).await;
        let took = began.elapsed().as_secs_f64();
        match ran {
            Ok(()) => println!("test {title} ... ok ({took:.2}s)"),
            Err(error) => {
                println!("test {title} ... FAILED: {}", said(&*error.into_panic()));
                failed.push(*title);
            }
        }
    }
    let page = Arc::try_unwrap(page).ok().unwrap();
    page.close().await;
    drop(server);
    let seconds = began.elapsed().as_secs_f64();
    if failed.is_empty() {
        println!(
            "\ntest result: ok. {} passed; 0 failed; finished in {seconds:.2}s\n",
            tests.len()
        );
        std::process::ExitCode::SUCCESS
    } else {
        println!("\nfailures:");
        for title in &failed {
            println!("    {title}");
        }
        println!(
            "\ntest result: FAILED. {} passed; {} failed; finished in {seconds:.2}s\n",
            tests.len() - failed.len(),
            failed.len()
        );
        std::process::ExitCode::from(101)
    }
}
