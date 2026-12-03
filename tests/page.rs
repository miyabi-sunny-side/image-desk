//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what overflows, and the colours the theme resolves
//! to. The rest of the page is tested in jsdom (client/src/**/*.test.ts).
//!
//! One browser and one server: the tests run one after another, in the order they are
//! written, each on a page of no state in a window of 1280 by 720 in the light. The server
//! draws with a stand-in for ComfyUI, and holds what the tests look at, made once before them:
//! a gacha of seven candidates, four drawn, one failed, one being drawn and one waiting, and the
//! finished pictures of the four drawn. `cargo test --test page -- <words>` runs the tests whose titles
//! hold any of the words; `--skip <words>` leaves those out.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Instant};

use browser::Page;
use painter::Painter;
use server::Server;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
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
    test!(
        "the candidates are squares of 128px 8px apart, drawn or not, beside the form on a wide window and below it on a narrow one",
        candidates_in_the_windows
    ),
    test!(
        "the finished pictures run on in rows beside the form, and sideways in one row on a narrow window",
        finals_in_the_windows
    ),
    test!(
        "the keys move a row down and up as the grid is laid out, and open a candidate within the window",
        keys_in_the_grid
    ),
    test!(
        "a finished picture fits the window until it is asked whole",
        final_whole
    ),
];

/// The gacha the tests look at: how many candidates it has, how many of them are drawn (the
/// next fails), and how many have their finished pictures drawn.
const CANDIDATES: usize = 7;
const DRAWN: usize = 4;
const FINALS: usize = 4;
/// Why the stand-in fails the candidate after those drawn.
const FAILURE: &str = "CUDA out of memory";

/// The background of the page in each theme (DESIGN.md, Colors).
const SUMI: &str = "rgb(25, 25, 25)";
const KINARI: &str = "rgb(250, 246, 239)";

// ---- the tests ----

/// Opens the page and waits until the server has told it what it is, which models it has, and
/// the gachas and finished pictures, and the pictures drawn are shown.
async fn open(page: &Page, server: &Server) {
    page.open(&server.url("/")).await;
    page.until(
        "the desk answers the page with its models and its lists",
        "const [candidates, finals] = arguments; \
         const loaded = (selector) => [...document.querySelectorAll(selector)] \
             .filter((image) => image.complete && image.naturalWidth > 0).length; \
         return document.querySelector('main')?.dataset.state === 'ready' \
            && document.querySelector('section.models')?.dataset.state === 'ready' \
            && document.querySelector('section.finals')?.dataset.state === 'ready' \
            && loaded('[data-region=candidates] [data-cell] img') === candidates \
            && loaded('[data-region=finals] [data-cell] img') === finals;",
        json!([DRAWN, FINALS]),
    )
    .await;
}

/// Where the header and its controls lie, how wide the page is, and its background; where the
/// column of the form lies in the page, and the model list in it.
const HEADER_JS: &str = "
const box = (selector) => document.querySelector(selector).getBoundingClientRect();
const header = box('header');
const title = box('header .title');
const menu = box('header .icon-btn');
const page = box('main');
const side = box('aside.side');
const picker = box('main select');
return {
  pageWidth: document.documentElement.scrollWidth,
  header: [header.top, header.width, header.height],
  titleLeft: title.left,
  menu: [innerWidth - menu.right, menu.width, menu.height],
  controls: document.querySelectorAll('header a, header button').length,
  background: getComputedStyle(document.body).backgroundColor,
  side: [side.left - page.left, page.right - side.right, side.width],
  picker: [picker.left - side.left, side.right - picker.right, picker.height],
};";

/// The numbers of `value`, a JSON array of them.
fn numbers(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_f64().unwrap())
        .collect()
}

/// Whether `a` is `b`, give or take a pixel.
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0
}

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
            // the column of the form: 400px wide on the left of a wide window, the whole of
            // the column of the page on a narrow one
            let side = numbers(&at["side"]);
            assert!(near(side[0], 12.0), "{look}: the form is not 12px in: {at}");
            if width >= 1024 {
                assert!(near(side[2], 400.0), "{look}: the form is not 400px: {at}");
            } else {
                assert!(
                    near(side[1], 12.0),
                    "{look}: the form does not span the column: {at}"
                );
            }
            let picker = numbers(&at["picker"]);
            assert!(
                near(picker[0], 0.0) && near(picker[1], 0.0),
                "{look}: the model list does not span the form: {at}"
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

/// Where the column of the form, the candidates and their cells lie, and what overflows.
const GRID_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const side = box(document.querySelector('aside.side'));
const feed = box(document.querySelector('[data-region=candidates]'));
const grid = document.querySelector('[data-region=candidates] .cells');
const cells = [...grid.querySelectorAll('[data-cell]')].map((cell) => {
  const at = box(cell);
  return [at.left, at.top, at.width, at.height, cell.dataset.state];
});
const failed = grid.querySelector('[data-cell][data-state=failed]');
const reason = box(failed.querySelector('.why'));
const cell = box(failed);
return {
  why: [reason.left - cell.left, cell.right - reason.right, cell.bottom - reason.bottom],
  pageWidth: document.documentElement.scrollWidth,
  side: [side.left, side.top, side.width, side.bottom],
  feed: [feed.left, feed.top, feed.width],
  grid: box(grid).width,
  cells,
};";

async fn candidates_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1440, 900), (1280, 720), (375, 812), (320, 640)] {
        for theme in ["dark", "light"] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open(&page, &server).await;
            let at = page.js(GRID_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            let cells: Vec<&Value> = at["cells"].as_array().unwrap().iter().collect();
            assert_eq!(cells.len(), CANDIDATES, "{look}: {at}");
            let states: Vec<&str> = cells.iter().map(|c| c[4].as_str().unwrap()).collect();
            assert_eq!(
                states,
                [
                    "done", "done", "done", "done", "failed", "running", "waiting"
                ],
                "{look}"
            );
            let why = numbers(&at["why"]);
            assert!(
                why[0] >= -0.5 && why[1] >= -0.5 && why[2] >= -0.5,
                "{look}: the reason a candidate failed leaves its cell: {at}"
            );
            let grid = at["grid"].as_f64().unwrap();
            // three to a row where three squares of 128px do not fit
            let side = if grid >= 3.0 * 128.0 + 16.0 {
                128.0
            } else {
                (grid - 16.0) / 3.0
            };
            for cell in &cells {
                let (w, h) = (cell[2].as_f64().unwrap(), cell[3].as_f64().unwrap());
                assert!(
                    near(w, side) && near(h, side),
                    "{look}: a cell, drawn or not, is not a square of {side}px: {at}"
                );
            }
            let gap = cells[1][0].as_f64().unwrap() - cells[0][0].as_f64().unwrap() - side;
            assert!(near(gap, 8.0), "{look}: the cells are not 8px apart: {at}");
            let in_row = cells
                .iter()
                .filter(|c| near(c[1].as_f64().unwrap(), cells[0][1].as_f64().unwrap()))
                .count();
            let fits = (1..=CANDIDATES)
                .filter(|&n| {
                    f64::from(u32::try_from(n).unwrap()) * (side + 8.0) - 8.0 <= grid + 0.5
                })
                .count();
            assert_eq!(in_row, fits, "{look}: a row does not hold what fits: {at}");
            let (form, feed) = (numbers(&at["side"]), numbers(&at["feed"]));
            if width >= 1024 {
                assert!(
                    feed[0] >= form[0] + 400.0 + 24.0 - 1.0 && near(feed[1], form[1]),
                    "{look}: the candidates are not beside the form: {at}"
                );
            } else {
                assert!(
                    feed[1] >= form[3],
                    "{look}: the candidates are not below the form: {at}"
                );
            }
        }
    }
}

/// Where the finished pictures lie, and how wide their list is against what it shows.
const FINALS_JS: &str = "
const list = document.querySelector('[data-region=finals] .cells');
const cells = [...list.querySelectorAll('[data-cell]')].map((cell) => {
  const at = cell.getBoundingClientRect();
  return [at.left, at.top, at.width];
});
return {
  pageWidth: document.documentElement.scrollWidth,
  cells,
  list: [list.scrollWidth, list.clientWidth],
};";

async fn finals_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height, rows) in [(1280, 720, 2), (375, 812, 1), (320, 640, 1)] {
        for theme in ["dark", "light"] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open(&page, &server).await;
            let at = page.js(FINALS_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            let cells = at["cells"].as_array().unwrap();
            assert_eq!(cells.len(), FINALS, "{look}: {at}");
            let rows_seen = 1 + cells
                .windows(2)
                .filter(|pair| !near(pair[0][1].as_f64().unwrap(), pair[1][1].as_f64().unwrap()))
                .count();
            assert_eq!(rows_seen, rows, "{look}: the rows of the list: {at}");
            if rows == 1 {
                let list = numbers(&at["list"]);
                assert!(
                    list[0] > list[1],
                    "{look}: the list does not run on sideways within itself: {at}"
                );
            }
        }
    }
}

/// The index among the candidates of the cell in focus, and where the dialog lies.
const FOCUS_JS: &str = "
const cells = [...document.querySelectorAll('[data-region=candidates] [data-cell]')];
const dialog = document.querySelector('[role=dialog]');
const at = dialog?.getBoundingClientRect();
const picture = dialog?.querySelector('img');
return {
  focused: cells.indexOf(document.activeElement),
  title: dialog?.getAttribute('aria-label') ?? null,
  dialog: at ? [at.left, innerWidth - at.right, at.top, innerHeight - at.bottom] : null,
  picture: picture ? [picture.getBoundingClientRect().width, picture.naturalWidth] : null,
  pageWidth: document.documentElement.scrollWidth,
};";

/// The keys of `WebDriver` for the keys that are no characters.
const DOWN: &str = "\u{E015}";
const ENTER: &str = "\u{E007}";
const ESCAPE: &str = "\u{E00C}";

async fn keys_in_the_grid(page: Arc<Page>, server: Arc<Server>) {
    // six squares to a row beside the form, three in a narrow window
    for (width, height, columns) in [(1280, 720, 6), (375, 812, 3)] {
        let look = format!("{width}x{height}");
        page.look("dark", width, height).await;
        open(&page, &server).await;
        page.js(
            "document.querySelector('[data-region=candidates] [data-cell]').focus();",
            Value::Null,
        )
        .await;
        page.keys(&[DOWN]).await;
        let at = page.js(FOCUS_JS, Value::Null).await;
        assert_eq!(at["focused"], columns, "{look}: down is not a row on: {at}");
        page.keys(&["k", "l"]).await;
        let at = page.js(FOCUS_JS, Value::Null).await;
        assert_eq!(at["focused"], 1, "{look}: up and right: {at}");

        page.keys(&[ENTER]).await;
        page.until(
            "the candidate opens with its draft",
            "return document.querySelector('[role=dialog] img')?.naturalWidth > 0;",
            Value::Null,
        )
        .await;
        let at = page.js(FOCUS_JS, Value::Null).await;
        assert_eq!(at["title"], "候補 2/7", "{look}: {at}");
        let dialog = numbers(&at["dialog"]);
        assert!(
            dialog[0] >= 16.0 && near(dialog[0], dialog[1]) && dialog[2] >= 0.0 && dialog[3] >= 0.0,
            "{look}: the viewer is not within the window: {at}"
        );
        let picture = numbers(&at["picture"]);
        assert!(
            near(picture[1], 384.0) && picture[0] <= 384.5 && picture[0] <= f64::from(width) - 32.0,
            "{look}: the draft is not shown at most at its own size: {at}"
        );
        assert_eq!(at["pageWidth"], width, "{look}: {at}");
        page.keys(&["l"]).await;
        page.until(
            "the next candidate is shown",
            "return document.querySelector('[role=dialog]')?.getAttribute('aria-label') === '候補 3/7';",
            Value::Null,
        )
        .await;
        page.keys(&[ESCAPE]).await;
        page.until(
            "the keys are back on the candidate last shown",
            "const cells = [...document.querySelectorAll('[data-region=candidates] [data-cell]')]; \
             return !document.querySelector('[role=dialog]') && cells.indexOf(document.activeElement) === 2;",
            Value::Null,
        )
        .await;
    }
}

/// Where the finished picture lies in its frame, and how far the frame scrolls.
const WHOLE_JS: &str = "
const frame = document.querySelector('[role=dialog] .frame');
const picture = frame.querySelector('img').getBoundingClientRect();
const dialog = document.querySelector('[role=dialog]').getBoundingClientRect();
return {
  dialog: [dialog.left, innerWidth - dialog.right, dialog.top, innerHeight - dialog.bottom],
  picture: [picture.width, picture.height],
  frame: [frame.scrollWidth, frame.clientWidth, frame.scrollHeight, frame.clientHeight],
  pageWidth: document.documentElement.scrollWidth,
};";

async fn final_whole(page: Arc<Page>, server: Arc<Server>) {
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    page.js(
        "document.querySelector('[data-region=finals] [data-cell]').click();",
        Value::Null,
    )
    .await;
    page.until(
        "the finished picture is shown",
        "return document.querySelector('[role=dialog] .frame img')?.naturalWidth > 0;",
        Value::Null,
    )
    .await;
    let at = page.js(WHOLE_JS, Value::Null).await;
    // as high as the window lets it be, beside what it was drawn from
    let picture = numbers(&at["picture"]);
    assert!(
        near(picture[1], 720.0 * 0.8 - 100.0 - 2.0) && near(picture[0], picture[1]),
        "the picture does not fit the height of the window, in its shape: {at}"
    );
    let dialog = numbers(&at["dialog"]);
    assert!(
        near(dialog[0], dialog[1]) && dialog[0] >= 16.0 && dialog[2] >= 0.0 && dialog[3] >= 0.0,
        "the viewer is not in the middle of the window: {at}"
    );
    click(&page, "[role=dialog] button", "原寸").await;
    let at = page.js(WHOLE_JS, Value::Null).await;
    assert_eq!(
        at["picture"],
        json!([1024, 1024]),
        "not at its own size: {at}"
    );
    let frame = numbers(&at["frame"]);
    assert!(
        frame[2] > frame[3] && frame[3] <= 720.0 * 0.8 - 100.0,
        "the frame does not scroll over the picture: {at}"
    );
    assert_eq!(at["pageWidth"], 1280, "{at}");
}

// ---- running them ----

/// What `path` of the server answers once `holds` of it, waiting at most twenty seconds.
async fn until(server: &Server, path: &str, holds: impl Fn(&Value) -> bool) -> Value {
    let http = reqwest::Client::new();
    for _ in 0..1000 {
        let body: Value = http
            .get(server.url(path))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        if holds(&body) {
            return body;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("{path} never came to what was waited for");
}

/// Has the server hold a gacha of seven: four drawn, one failed, one being drawn and one
/// waiting, and the finished pictures of the four drawn.
async fn prepare(painter: &Painter, server: &Server) {
    // the seeds follow the first, 1
    painter.fail(1 + DRAWN as u64);
    let http = reqwest::Client::new();
    let gacha: Value = http
        .post(server.url("/api/gachas"))
        .json(&json!({"model": "anima-turbo-v1.2", "positive": "a lighthouse on a cliff at dusk", "count": CANDIDATES, "seed": 1}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let path = format!("/api/gachas/{}", gacha["id"]);
    let done = |gacha: &Value, n: usize| {
        gacha["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["state"] == "done")
            .count()
            == n
    };
    painter.let_through(DRAWN);
    let gacha = until(server, &path, |gacha| done(gacha, DRAWN)).await;
    // the finished pictures go before the drafts that wait, after the one being drawn
    for candidate in &gacha["candidates"].as_array().unwrap()[..FINALS] {
        let answer = http
            .post(server.url("/api/finals"))
            .json(&json!({"candidate": candidate["id"]}))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 201, "the finished picture is asked for");
    }
    painter.let_through(1 + FINALS);
    until(server, "/api/finals", |finals| {
        finals["finals"]
            .as_array()
            .is_some_and(|all| all.iter().filter(|f| f["state"] == "done").count() == FINALS)
    })
    .await;
    let gacha = until(server, &path, |gacha| {
        gacha["candidates"][DRAWN + 1]["state"] == "running"
    })
    .await;
    assert_eq!(gacha["candidates"][DRAWN]["state"], "failed", "{gacha}");
    assert_eq!(
        gacha["candidates"][DRAWN]["error"]
            .as_str()
            .map(|why| why.contains(FAILURE)),
        Some(true),
        "{gacha}"
    );
}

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
    // a ComfyUI that has the files of the Anima models of the built-in catalog and no others,
    // and draws a prompt only when it is let through
    let painter = Painter::start(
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
        true,
    )
    .await;
    let settings = home.path().join("settings.yaml");
    std::fs::write(&settings, format!("comfyui: {}\n", painter.address)).unwrap();
    let server = Arc::new(Server::start(home.path(), |command| {
        command.arg("--config").arg(&settings);
    }));
    prepare(&painter, &server).await;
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
