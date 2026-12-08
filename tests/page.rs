//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what overflows, and the colours the theme resolves
//! to. The rest of the page is tested in happy-dom (client/src/**/*.test.ts).
//!
//! One `chrome-headless-shell` browser over CDP shared across up to four concurrent
//! `BrowserContext`s: read-only tests share a prepared server while tests that mutate server
//! state run sequentially against an isolated prepared server. Each test starts in its own
//! clean `BrowserContext` in a 1280 by 720 light window. The server draws with a stand-in for
//! ComfyUI, and holds what the tests look at, made once per server: a gacha of three landscape
//! candidates, all drawn, and the finished picture of the first; then one of seven squares,
//! four drawn, one failed, one being drawn and one waiting, and the finished pictures of the
//! four drawn. Set `CHROME_CDP_URL=ws://...` to reuse an already running `chrome-headless-shell`.
//! `cargo test --test page -- <words>` runs the tests whose titles hold any of the words;
//! `--skip <words>` leaves those out.
#![allow(clippy::unwrap_used)] // helpers outside #[test] fns
use serde_json::{Value, json};
use std::{future::Future, pin::Pin, sync::Arc, time::Instant};
use tokio::sync::Semaphore;

use browser::{Browser, Page};
use painter::Painter;
use server::Server;

#[path = "support/browser.rs"]
mod browser;
#[path = "support/cdp.rs"]
mod cdp;
#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_held.rs"]
mod painter_held;
#[path = "support/server.rs"]
mod server;

/// Maximum number of concurrent `BrowserContext`s sharing the single browser process.
const CONCURRENCY: usize = 4;

type Run = Pin<Box<dyn Future<Output = ()> + Send>>;
/// A test: its title, and what it does on the page of the server.
type Test = (&'static str, fn(Arc<Page>, Arc<Server>) -> Run);

macro_rules! test {
    ($title:literal, $test:ident) => {
        ($title, |page, server| Box::pin($test(page, server)))
    };
}

/// Read-only tests that share one prepared server concurrently across isolated `BrowserContext`s.
const READ_ONLY: &[Test] = &[
    test!(
        "the rail of a wide window and the bar of a narrow one hold the screens, and the bar of a desk its form's button, its tabs and the sizes, in four windows in the dark and the light, and the page stays within them",
        shell_in_the_windows
    ),
    test!(
        "the menu of a narrow window opens from its left edge over the page, and the theme chosen outlasts a reload",
        menu_and_theme
    ),
    test!(
        "the candidates fill the width in columns of the size chosen, of the shape of their gacha whether drawn or not, across the window with the form put away, and what asks for a finished picture shows under a pointer alone",
        candidates_in_the_windows
    ),
    test!(
        "the finished pictures stand in rows of the height chosen in the place of the candidates, each of its shape, and never widen the page",
        finals_in_the_windows
    ),
    test!(
        "the keys move a row down and up as the grids are laid out, and open a draft at its own size within the window",
        keys_in_the_grid
    ),
    test!(
        "the keys are never left under the band as Tab and Shift+Tab go through the page",
        focus_clear_of_the_band
    ),
    test!(
        "a held Enter opens a candidate and asks for nothing",
        held_enter
    ),
    test!(
        "a finished picture is as large as the window lets it be, above its conditions where beside would leave it small, and its controls stay in view at its own size",
        final_in_the_windows
    ),
    test!(
        "fullscreen viewing maximizes the picture with a quiet corner exit, steps with arrow keys, and returns to the normal viewer on Escape or click",
        fullscreen_viewer_in_the_windows
    ),
    test!(
        "the settings stand in one column within the window, stay on a reload, and Back goes to the gachas",
        settings_in_the_windows
    ),
    test!(
        "the screens that are no desk stay within 1440x900 in dark and light, the shelf and the album across it and the others in one column, the row at their head on one line",
        screens_1440x900
    ),
    test!(
        "the screens that are no desk stay within 1280x720 in dark and light, the shelf and the album across it and the others in one column, the row at their head on one line",
        screens_1280x720
    ),
    test!(
        "the screens that are no desk stay within 768x1024 in dark and light, the shelf and the album across it and the others in one column, the row at their head on one line",
        screens_768x1024
    ),
    test!(
        "the screens that are no desk stay within 375x812 in dark and light, the shelf and the album across it and the others in one column",
        screens_375x812
    ),
    test!(
        "the screens that are no desk stay within 320x640 in dark and light, the shelf and the album across it and the others in one column",
        screens_320x640
    ),
    test!(
        "the candidates open under the caret's line within the window, also at its right edge, for an item that wraps, in a field scrolled, near its bottom and in a low window, and a candidate chosen is undone",
        candidates_by_the_caret
    ),
    test!(
        "the draw button keeps its place at the foot of the form in a wide window whatever is written or unfolded, and in a narrow one does not move with what is written or the model",
        draw_button_in_its_place
    ),
    test!(
        "Ctrl+R opens the history from the page and from a field without loading the page again, and a prompt brought back is undone by Ctrl+Z",
        history_by_ctrl_r
    ),
    test!(
        "the candidates of the prompt of a set open under the caret's line over its dialog, within the window",
        candidates_in_a_dialog
    ),
    test!(
        "what sends the form of each desk is in a window of 1280 by 720 without scrolling",
        send_in_a_low_window
    ),
    test!(
        "a hand moved fast over a picture paints a line unbroken, a touch paints rather than scrolls, and the mask asked with is the picture's size",
        mask_painted
    ),
    test!(
        "the buttons of a template's dialog in a low window, and the choices of the shelf's bar in a narrow one, are seen without scrolling the page",
        seen_in_low_and_narrow_windows
    ),
    test!(
        "no field of the edit lies under what sends it, with more models asked of, why a picture is not taken told and none in, and what sends it is in a low window",
        fields_clear_of_the_send
    ),
    test!(
        "the fields of the edit and of a template's dialog show a line and a shade at an end only while more of them lies past it",
        cues_while_more
    ),
    test!(
        "the picture drawn again is seen whole with the button that asks, without scrolling, in a narrow, a tall and a low window",
        inpaint_in_the_windows
    ),
    test!(
        "the words by their categories take the place of the pictures in a wide window, in columns across it, and give it back with the keys; at 375 they let the menu open over them, and the end of the page and a cell the keys are on come above them",
        words_in_the_windows
    ),
    test!(
        "the menu of a picture opens back from the right and the bottom edge of the window, and in a small window lies within it, scrolling within itself",
        menu_of_a_picture
    ),
    test!(
        "prompt tools with llm and lora badge wrap without overflow, and preset and lora pickers fit and restore focus in wide and narrow windows",
        prompt_tools_and_pickers_in_the_windows
    ),
    test!(
        "controlnet slots and guided ranges fit without overflow in gacha and img2img across wide and narrow windows",
        controlnet_and_guided_range_in_the_windows
    ),
    test!(
        "poses, pose editor, and 3d models screens focus their heading, keep one primary button, and stay within wide and narrow windows",
        poses_and_models3d_in_the_windows
    ),
    test!(
        "all 6 edit workbench modes fit wide and narrow windows without overflow or truncated tabs, keep one primary button, and show 360 turnarounds",
        edit_workbench_modes_in_the_windows
    ),
];

/// Tests that mutate server state (queue hold, gacha submission, picture import/deletion),
/// run sequentially against their own isolated prepared server.
const MUTATING: &[Test] = &[
    test!(
        "what stands in the band (the queue held) stays clear of the rest of the band in wide and narrow windows",
        standing_in_the_band_test
    ),
    test!(
        "a gacha drawn from a narrow window is brought into view, with the keys on its first cell",
        drawn_in_a_narrow_window
    ),
    test!(
        "shelf deletes pictures consecutively from viewer and context menu without confirmation while keeping 409 protection",
        shelf_consecutive_deletes
    ),
];

/// The gachas the tests look at. The last asked for, of squares: how many candidates it has,
/// how many of them are drawn (the next fails), and how many have their finished pictures
/// drawn. Before it, one of the shape of `WIDE`, all drawn, with the finished picture of its
/// first.
const CANDIDATES: usize = 7;
const DRAWN: usize = 4;
const WIDE: (u32, u32) = (1344, 768);
const WIDE_DRAWN: usize = 3;
const FINALS: usize = DRAWN + 1;
/// Why the stand-in fails the candidate after those drawn.
const FAILURE: &str = "CUDA out of memory";

/// The background of the page in each theme (DESIGN.md, Colors).
const SUMI: &str = "rgb(17, 20, 22)";
const KINARI: &str = "rgb(247, 246, 242)";

// ---- the tests ----

/// Opens the page and waits until the server has told it what it is, which models it has and
/// its gachas, and the candidates drawn are shown.
async fn open(page: &Page, server: &Server) {
    page.open(&server.url("/")).await;
    page.until(
        "the desk answers the page with its models and its gachas",
        "const drawn = [...document.querySelectorAll('[data-region=candidates] [data-cell] img')] \
             .filter((image) => image.complete && image.naturalWidth > 0).length; \
         return document.querySelector('main')?.dataset.state === 'ready' \
            && document.querySelector('section.models')?.dataset.state === 'ready' \
            && drawn === arguments[0];",
        json!([DRAWN + WIDE_DRAWN]),
    )
    .await;
}

/// Opens the page on the pictures finished lately, in the place of the candidates.
async fn open_shelf(page: &Page, server: &Server) {
    open(page, server).await;
    page.js("document.getElementById('tab-shelf').click();", Value::Null)
        .await;
    page.until(
        "the finished pictures are listed",
        "const cells = [...document.querySelectorAll('[data-region=finals] [data-cell]')]; \
         return cells.length === arguments[0] && cells[0].querySelector('img')?.naturalWidth > 0;",
        json!([FINALS]),
    )
    .await;
}

/// How wide the page is and its background; where the rail lies with what it holds, the band at
/// the top with what it holds, and the bar of the desk with what it holds: each by its name,
/// how it is marked (the screen shown, the tab or the size chosen) and where it lies. What
/// stands (the queue held) and whether it is cut short; whether the mark is drawn, and the
/// marks the tab is told of; where the form, its model list and the pictures lie.
const SHELL_JS: &str = "
const at = (element) => {
  const box = element.getBoundingClientRect();
  return [box.left, box.right, box.top, box.bottom];
};
const held = (within) => [...within.querySelectorAll('a, button')]
  .filter((one) => one.getClientRects().length > 0)
  .map((one) => [one.getAttribute('aria-label') ?? one.textContent.trim(),
    one.getAttribute('aria-current') ?? one.getAttribute('aria-selected')
      ?? one.getAttribute('aria-checked'), ...at(one)]);
const rail = document.querySelector('nav.rail');
const band = document.querySelector('[data-band]');
const bar = document.querySelector('.bar');
const side = at(document.querySelector('aside.side'));
const picker = at(document.querySelector('main select'));
const mark = document.querySelector('.brand img');
const told = document.querySelector('[data-band] .status .told');
return {
  pageWidth: document.documentElement.scrollWidth,
  background: getComputedStyle(document.body).backgroundColor,
  rail: rail === null ? null : at(rail),
  inRail: rail === null ? [] : held(rail),
  band: at(band),
  inBand: held(band),
  bar: at(bar),
  inBar: held(bar),
  told: told === null ? null
    : {text: told.textContent.trim(), cut: told.scrollWidth > told.clientWidth},
  mark: mark.complete && mark.naturalWidth > 0,
  icons: [...document.querySelectorAll('link[rel=icon]')].map((link) => link.getAttribute('href')),
  side,
  picker: [picker[0] - side[0], side[1] - picker[1], picker[3] - picker[2]],
  pictures: at(document.querySelector('.pictures')),
};";

/// What the rail holds, from its head to its foot: the name, the screens in their groups, the
/// theme and the settings. The menu of a narrow window lists all but the name.
const RAIL: [&str; 14] = [
    "image-desk",
    "ガチャ",
    "加工",
    "型と流れ",
    "棚",
    "アルバム",
    "受信箱",
    "キャラクター",
    "ポーズ",
    "3Dモデル",
    "LoRA",
    "プロンプトセット",
    "テーマ",
    "設定",
];
/// What the bar of a desk holds, in its order.
const BAR: [&str; 6] = ["入力パネル", "候補フィード", "最近の棚", "S", "M", "L"];
/// How wide the rail of a wide window is, how high the bar at its top, and how wide the form
/// beside its pictures (global.sass).
const RAIL_WIDE: f64 = 68.0;
const BAR_HIGH: f64 = 44.0;
const FORM_WIDE: f64 = 368.0;
/// How high the bar at the top of a narrow window is.
const TOP_HIGH: f64 = 48.0;

/// The names of what `held` (as `SHELL_JS` tells it) holds, in its order.
fn names(held: &Value) -> Vec<&str> {
    held.as_array()
        .unwrap()
        .iter()
        .map(|one| one[0].as_str().unwrap())
        .collect()
}

/// The names of those of `held` marked with `mark`.
fn marked<'a>(held: &'a Value, mark: &str) -> Vec<&'a str> {
    held.as_array()
        .unwrap()
        .iter()
        .filter(|one| one[1] == mark)
        .map(|one| one[0].as_str().unwrap())
        .collect()
}

/// Checks that each of `held` lies within `within`, after the one before it and over none:
/// along a row, or `down` a column.
fn assert_in_a_line(held: &Value, within: &Value, down: bool, look: &str) {
    let within = numbers(within);
    let (from, to) = if down { (2, 3) } else { (0, 1) };
    let mut end = within[from];
    for one in held.as_array().unwrap() {
        let place = numbers(&json!([one[2], one[3], one[4], one[5]]));
        assert!(
            place[0] >= within[0] - 0.5
                && place[1] <= within[1] + 0.5
                && place[2] >= within[2] - 0.5
                && place[3] <= within[3] + 0.5
                && place[1] > place[0],
            "{look}: {} is not within what holds it: {held}",
            one[0]
        );
        assert!(
            place[from] >= end - 0.5,
            "{look}: {} lies over what is before it: {held}",
            one[0]
        );
        end = place[to];
    }
}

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

async fn shell_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1440, 900), (1280, 720), (375, 812), (320, 640)] {
        for (theme, background) in [("dark", SUMI), ("light", KINARI)] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open(&page, &server).await;
            let at = page.js(SHELL_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            assert_eq!(
                at["background"], background,
                "{look}: the background is not the theme's: {at}"
            );
            assert_eq!(at["mark"], true, "{look}: the mark is not drawn: {at}");
            assert_eq!(
                at["icons"],
                json!(["/favicon.svg", "/favicon.png"]),
                "{look}: the tab is not told of the marks: {at}"
            );
            let wide = width >= 1024;
            assert_band(&at, width, &look);
            if wide {
                assert_eq!(
                    numbers(&at["rail"]),
                    [0.0, RAIL_WIDE, 0.0, f64::from(height)],
                    "{look}: the rail is not 68px down the left of the window: {at}"
                );
                assert_eq!(
                    names(&at["inRail"]),
                    RAIL,
                    "{look}: the rail does not hold the screens: {at}"
                );
                assert_eq!(
                    marked(&at["inRail"], "page"),
                    ["ガチャ"],
                    "{look}: the screen shown is not the one marked: {at}"
                );
                assert_in_a_line(&at["inRail"], &at["rail"], true, &look);
            } else {
                assert!(
                    at["rail"].is_null(),
                    "{look}: a narrow window has a rail: {at}"
                );
                assert_eq!(
                    names(&at["inBand"]),
                    ["メニュー", "image-desk"],
                    "{look}: the bar at the top holds other than the menu and the name: {at}"
                );
            }
            assert_eq!(
                names(&at["inBar"]),
                BAR,
                "{look}: the bar of the desk does not hold its form's button, its tabs and the sizes: {at}"
            );
            assert_eq!(
                marked(&at["inBar"], "true"),
                ["候補フィード", "M"],
                "{look}: the tab and the size shown are not the ones marked: {at}"
            );
            assert_in_a_line(&at["inBar"], &at["bar"], false, &look);
            let bar = numbers(&at["bar"]);
            assert!(
                near(bar[3] - bar[2], BAR_HIGH),
                "{look}: the bar of the desk is not 44px high: {at}"
            );
            assert_form(&at, width, height, &look);
        }
    }
}

/// Checks the form told of by `SHELL_JS`, with its model list, against the pictures.
fn assert_form(at: &Value, width: u32, height: u32, look: &str) {
    let wide = width >= 1024;
    // the form: a panel under the bar beside the pictures in a wide window, the whole
    // of the column above them in a narrow one
    let (form, pictures) = (numbers(&at["side"]), numbers(&at["pictures"]));
    if wide {
        assert!(
            near(form[0], RAIL_WIDE)
                && near(form[1] - form[0], FORM_WIDE)
                && near(form[2], BAR_HIGH)
                && near(form[3], f64::from(height)),
            "{look}: the form is not 368px beside the rail, from the bar to the foot: {at}"
        );
        assert!(
            near(pictures[0], form[1]) && near(pictures[2], form[2]),
            "{look}: the pictures are not beside the form: {at}"
        );
    } else {
        assert!(
            near(form[0], f64::from(width) - form[1]) && form[0] >= 11.5,
            "{look}: the form does not span the column: {at}"
        );
        assert!(
            pictures[2] >= form[3],
            "{look}: the pictures are not below the form: {at}"
        );
    }
    let picker = numbers(&at["picker"]);
    assert!(
        near(picker[0], picker[1]) && picker[0] <= 32.0,
        "{look}: the model list does not span the form: {at}"
    );
    assert!(
        picker[2] >= 44.0,
        "{look}: the model list is lower than 44px: {at}"
    );
}

/// Checks the band at the top told of by `SHELL_JS`: beside the rail and 44px high in a wide
/// window, across a narrow one and 48px high, what it holds in one row.
fn assert_band(at: &Value, width: u32, look: &str) {
    let (left, high) = if width >= 1024 {
        (RAIL_WIDE, BAR_HIGH)
    } else {
        (0.0, TOP_HIGH)
    };
    assert_eq!(
        numbers(&at["band"]),
        [left, f64::from(width), 0.0, high],
        "{look}: the band is not {high}px high across the top: {at}"
    );
    assert_in_a_line(&at["inBand"], &at["band"], false, look);
}

/// What stands (the queue held) is told at the end of the band, over nothing in it, also in
/// the narrowest of the wide windows and of the narrow ones.
async fn standing_in_the_band(page: &Page, server: &Server) {
    let http = reqwest::Client::new();
    let held = http
        .put(server.url("/api/hold"))
        .json(&json!({"by": "page", "reason": "the band is measured"}))
        .send()
        .await
        .unwrap();
    assert_eq!(held.status(), 200, "the queue is held");
    let mut measured = Vec::new();
    for (width, height) in [(1280, 720), (1024, 768), (320, 640)] {
        page.look("light", width, height).await;
        open(page, server).await;
        page.until(
            "the band tells that the queue is held",
            "return document.querySelector('[data-band] .standing button') !== null;",
            Value::Null,
        )
        .await;
        measured.push((width, page.js(SHELL_JS, Value::Null).await));
    }
    // the queue goes on for the tests after this one, whatever was measured
    let lifted = http
        .delete(server.url("/api/hold?by=page"))
        .send()
        .await
        .unwrap();
    assert_eq!(lifted.status(), 200, "the hold is lifted");
    for (width, at) in measured {
        let look = format!("{width} wide with the queue held");
        assert_eq!(
            at["pageWidth"], width,
            "{look}: the page is wider than the window: {at}"
        );
        assert_eq!(
            at["told"]["text"], "待機列を停止中",
            "{look}: the band does not tell that the queue is held: {at}"
        );
        assert_eq!(
            at["told"]["cut"], false,
            "{look}: what stands is cut short where there is room for it: {at}"
        );
        assert_eq!(
            names(&at["inBand"]).last(),
            Some(&"待機列を停止中"),
            "{look}: what stands is not at the end of the band: {at}"
        );
        assert_band(&at, width, &look);
    }
}

async fn standing_in_the_band_test(page: Arc<Page>, server: Arc<Server>) {
    standing_in_the_band(&page, &server).await;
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

/// Where the menu lies in the window, what it lists and which of it is the screen shown, whether
/// its ends are within the window, and whether it is what is seen where it lies.
const MENU_JS: &str = "
const menu = document.querySelector('nav.menu');
if (menu === null) return null;
const at = menu.getBoundingClientRect();
const rows = [...menu.querySelectorAll('a, button')];
const first = rows[0].getBoundingClientRect();
const last = rows[rows.length - 1].getBoundingClientRect();
return {
  pageWidth: document.documentElement.scrollWidth,
  menu: [at.left, at.top, at.width, innerHeight - at.bottom],
  rows: rows.map((row) => row.textContent.trim()),
  shown: rows.filter((row) => row.getAttribute('aria-current') === 'page')
    .map((row) => row.textContent.trim()),
  inside: first.top >= 0 && last.bottom <= innerHeight,
  over: rows[0].contains(document.elementFromPoint(
    first.left + first.width / 2, first.top + first.height / 2)),
  expanded: document.querySelector('[aria-controls=menu]').getAttribute('aria-expanded'),
  radii: [getComputedStyle(menu).borderTopRightRadius, getComputedStyle(menu).borderBottomRightRadius],
};";
const DIALOG_JS: &str = "
const dialog = document.querySelector('[role=dialog]')?.getBoundingClientRect();
if (dialog === undefined) return null;
return {
  pageWidth: document.documentElement.scrollWidth,
  sides: [dialog.left, innerWidth - dialog.right],
  inside: dialog.top >= 0 && dialog.bottom <= innerHeight,
};";

/// Checks that the dialog of the theme, once it is open, is in the middle of the window.
async fn theme_in_the_window(page: &Page, width: u32, look: &str) {
    let at = page
        .until("the dialog of the theme", DIALOG_JS, Value::Null)
        .await;
    assert_eq!(
        at["pageWidth"], width,
        "{look}: the dialog widens the page: {at}"
    );
    let sides = numbers(&at["sides"]);
    assert!(
        near(sides[0], sides[1]) && sides[0] >= 16.0,
        "{look}: the dialog is not in the middle with room on both sides: {at}"
    );
    assert_eq!(
        at["inside"], true,
        "{look}: the dialog leaves the window: {at}"
    );
}

async fn menu_and_theme(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(320, 640), (768, 1024)] {
        let look = format!("{width}x{height}");
        page.look("dark", width, height).await;
        open(&page, &server).await;
        page.js(
            "document.querySelector('[aria-controls=menu]').click();",
            Value::Null,
        )
        .await;
        page.until(
            "the menu opens",
            "const menu = document.querySelector('nav.menu'); \
             return menu !== null && menu.getAnimations().every((a) => a.playState !== 'running');",
            Value::Null,
        )
        .await;
        // it slides in: measured once it is where it stays
        let at = page.settled(MENU_JS, Value::Null).await;
        assert_eq!(
            at["pageWidth"], width,
            "{look}: the menu widens the page: {at}"
        );
        let menu = numbers(&at["menu"]);
        let wide = f64::from(width - 48).min(280.0);
        assert!(
            near(menu[0], 0.0) && near(menu[1], 0.0) && near(menu[2], wide) && near(menu[3], 0.0),
            "{look}: the menu is not {wide}px from the left edge, as high as the window: {at}"
        );
        assert_eq!(
            at["rows"],
            json!(&RAIL[1..]),
            "{look}: the menu does not list the screens, the theme and the settings: {at}"
        );
        assert_eq!(
            at["shown"],
            json!(["ガチャ"]),
            "{look}: the screen shown is not the one marked: {at}"
        );
        assert_eq!(
            (&at["inside"], &at["over"], &at["expanded"]),
            (&json!(true), &json!(true), &json!("true")),
            "{look}: the menu is not whole in the window over the page, told as open: {at}"
        );
        assert_eq!(
            at["radii"],
            json!(["12px", "12px"]),
            "{look}: the mobile drawer does not use 12px border radius: {at}"
        );
        click(&page, "nav.menu button", "テーマ").await;
        theme_in_the_window(&page, width, &look).await;
    }

    // a wide window has the theme at the foot of its rail
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    click(&page, "nav.rail button", "テーマ").await;
    theme_in_the_window(&page, 1280, "1280x720").await;

    // the system prefers the dark; the light chosen holds, also once the page is opened again
    assert_eq!(background(&page).await, SUMI, "the page is not dark first");
    click(&page, "[role=dialog] [role=radio]", "ライト").await;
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
    click(&page, "nav.rail button", "テーマ").await;
    click(&page, "[role=dialog] [role=radio]", "自動").await;
    assert_eq!(
        background(&page).await,
        SUMI,
        "back to the system's choice, the page is not dark"
    );
}

/// The size the pictures are shown at; where the form ends (none when it is put away) and the
/// pictures lie; each gacha: its head, its grid, and its cells with where they stand; where the
/// reason a candidate failed lies in its cell; and how many of what ask for a finished picture
/// are shown.
const GRID_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const side = document.querySelector('aside.side');
const pictures = box(document.querySelector('.pictures'));
const gachas = [...document.querySelectorAll('[data-gacha]')].map((gacha) => {
  const head = box(gacha.querySelector('.head'));
  const grid = box(gacha.querySelector('.cells'));
  const cells = [...gacha.querySelectorAll('[data-cell]')].map((cell) => {
    const at = box(cell);
    return [at.left, at.top, at.width, at.height, cell.dataset.state];
  });
  return {head: [head.left, head.right], grid: [grid.left, grid.right], cells};
});
const failed = document.querySelector('[data-cell][data-state=failed]');
const reason = box(failed.querySelector('.why'));
const cell = box(failed);
return {
  why: [reason.left - cell.left, cell.right - reason.right, cell.bottom - reason.bottom],
  pageWidth: document.documentElement.scrollWidth,
  size: document.querySelector('[data-thumbs]').dataset.thumbs,
  formEnd: side.hidden ? null : box(side).right,
  pictures: [pictures.left, pictures.right],
  asks: [...document.querySelectorAll('[data-ask-final]')]
    .filter((one) => one.getClientRects().length > 0).length,
  gachas,
};";

/// The sizes the pictures are shown at, each with how wide a cell is asked to be, the fewest a
/// row holds however narrow it is, and how far apart the cells lie (global.sass).
const SIZES: [(&str, f64, u32, f64); 3] = [
    ("s", 128.0, 3, 8.0),
    ("m", 192.0, 2, 12.0),
    ("l", 272.0, 1, 12.0),
];

/// Checks the gachas told of by `GRID_JS`, shown at `size`: the squares, the last asked for,
/// first, then the landscape pictures; each in as many columns as fit at the width asked for,
/// which share the width of the grid, its cells of the shape of the gacha whether drawn or
/// not, and its head as wide as its grid.
fn assert_in_columns(at: &Value, size: &str, look: &str) {
    let (_, asked, least, gap) = SIZES.into_iter().find(|one| one.0 == size).unwrap();
    assert_eq!(at["size"], size, "{look}: the size shown: {at}");
    for (gacha, (shape, states)) in at["gachas"].as_array().unwrap().iter().zip([
        (
            (1.0, 1.0),
            &[
                "done", "done", "done", "done", "failed", "running", "waiting",
            ][..],
        ),
        (
            (f64::from(WIDE.0), f64::from(WIDE.1)),
            &["done", "done", "done"][..],
        ),
    ]) {
        let cells: Vec<&Value> = gacha["cells"].as_array().unwrap().iter().collect();
        let seen: Vec<&str> = cells.iter().map(|c| c[4].as_str().unwrap()).collect();
        assert_eq!(seen, states, "{look}");
        let grid = numbers(&gacha["grid"]);
        let width = grid[1] - grid[0];
        let least = f64::from(least);
        let narrowest = asked.min((width - (least - 1.0) * gap) / least);
        let tracks = (1..=32)
            .filter(|&n| f64::from(n) * (narrowest + gap) - gap <= width + 0.1)
            .count();
        let across = f64::from(u32::try_from(tracks).unwrap());
        let wide = (width - (across - 1.0) * gap) / across;
        let high = wide * shape.1 / shape.0;
        for cell in &cells {
            let (w, h) = (cell[2].as_f64().unwrap(), cell[3].as_f64().unwrap());
            assert!(
                near(w, wide) && near(h, high),
                "{look}: a cell, drawn or not, is not {wide} by {high}: {at}"
            );
        }
        let first_row = cells
            .iter()
            .filter(|c| near(c[1].as_f64().unwrap(), cells[0][1].as_f64().unwrap()))
            .count();
        assert_eq!(
            first_row,
            tracks.min(cells.len()),
            "{look}: a row does not hold what fits: {at}"
        );
        if first_row > 1 {
            let apart = cells[1][0].as_f64().unwrap() - cells[0][0].as_f64().unwrap() - wide;
            assert!(
                near(apart, gap),
                "{look}: the cells are not {gap}px apart: {at}"
            );
        }
        let head = numbers(&gacha["head"]);
        assert!(
            near(head[0], grid[0]) && near(head[1], grid[1]),
            "{look}: the head of a gacha is not as wide as its grid: {at}"
        );
    }
}

/// Where what asks for the finished picture of the second landscape candidate (drawn, and none
/// asked of it) lies within its cell, once it is shown.
const ASK_JS: &str = "
const cell = document.querySelectorAll('[data-gacha]')[1].querySelectorAll('[data-cell]')[1];
const ask = cell.parentElement.querySelector('[data-ask-final]');
if (ask === null || ask.getClientRects().length === 0) return null;
const [inner, outer] = [ask.getBoundingClientRect(), cell.getBoundingClientRect()];
return [inner.left - outer.left, outer.right - inner.right,
  inner.top - outer.top, outer.bottom - inner.bottom];";

async fn candidates_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [
        (1440, 900),
        (1280, 720),
        (768, 1024),
        (375, 812),
        (320, 640),
    ] {
        for theme in ["dark", "light"] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open(&page, &server).await;
            let at = page.settled(GRID_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            let why = numbers(&at["why"]);
            assert!(
                why[0] >= -0.5 && why[1] >= -0.5 && why[2] >= -0.5,
                "{look}: the reason a candidate failed leaves its cell: {at}"
            );
            assert_eq!(
                at["asks"], 0,
                "{look}: what asks for a finished picture is shown with no pointer over it: {at}"
            );
            assert_in_columns(&at, "m", &look);
        }
    }

    // the other sizes, in a wide window and in the narrowest; the size chosen outlasts a reload
    for (width, height) in [(1280, 720), (320, 640)] {
        page.look("dark", width, height).await;
        open(&page, &server).await;
        for size in ["s", "l"] {
            let look = format!("{width}x{height} at {size}");
            click(
                &page,
                "[role=radiogroup] [role=radio]",
                &size.to_uppercase(),
            )
            .await;
            let at = page.settled(GRID_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            assert_in_columns(&at, size, &look);
        }
        open(&page, &server).await;
        let at = page.settled(GRID_JS, Value::Null).await;
        assert_in_columns(&at, "l", &format!("{width}x{height} opened again"));
        click(&page, "[role=radiogroup] [role=radio]", "M").await;
    }

    // the form put away: the candidates take the window from the rail on, also once the page
    // is opened again
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    page.js(
        "document.querySelector('[aria-controls=side]').click();",
        Value::Null,
    )
    .await;
    for look in ["the form put away", "the form put away, opened again"] {
        let at = page.settled(GRID_JS, Value::Null).await;
        assert!(
            at["formEnd"].is_null(),
            "{look}: the form is still shown: {at}"
        );
        assert_eq!(
            numbers(&at["pictures"]),
            [RAIL_WIDE, 1280.0],
            "{look}: the pictures do not take the window from the rail on: {at}"
        );
        assert_eq!(at["pageWidth"], 1280, "{look}: the page widens: {at}");
        assert_in_columns(&at, "m", look);
        open(&page, &server).await;
    }

    // a pointer over a candidate drawn: what asks for its finished picture, within the cell
    let spot = page
        .js(
            "const cell = document.querySelectorAll('[data-gacha]')[1].querySelectorAll('[data-cell]')[1]; \
             cell.scrollIntoView({block: 'center'}); \
             const at = cell.getBoundingClientRect(); \
             return [Math.round(at.left + at.width / 2), Math.round(at.top + at.height / 2)];",
            Value::Null,
        )
        .await;
    page.pointer(&[json!({"type": "pointerMove", "x": spot[0], "y": spot[1]})])
        .await;
    let ask = page
        .until(
            "what asks for the finished picture shows under the pointer",
            ASK_JS,
            Value::Null,
        )
        .await;
    assert!(
        numbers(&ask).iter().all(|edge| *edge >= 0.0),
        "what asks for the finished picture leaves the cell: {ask}"
    );
    page.pointer(&[json!({"type": "pointerMove", "x": 0, "y": 0})])
        .await;
}

/// Where the list of the finished pictures and its cells lie, and whether the candidates are
/// shown with them.
const FINALS_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const list = box(document.querySelector('[data-region=finals] .cells'));
const cells = [...document.querySelectorAll('[data-region=finals] [data-cell]')].map((cell) => {
  const at = box(cell);
  return [at.left, at.top, at.width, at.height];
});
return {
  pageWidth: document.documentElement.scrollWidth,
  cells,
  list: [list.left, list.right],
  candidates: document.querySelector('[data-region=candidates]') !== null,
};";

async fn finals_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    // as high as the size shown asks: M first, then L chosen
    let (_, middle, ..) = SIZES[1];
    let (_, large, ..) = SIZES[2];
    for (width, height) in [(1280, 720), (768, 1024), (375, 812), (320, 640)] {
        for (theme, asked) in [("dark", middle), ("light", large)] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            open_shelf(&page, &server).await;
            if near(asked, large) {
                click(&page, "[role=radiogroup] [role=radio]", "L").await;
            }
            let at = page.settled(FINALS_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            assert_eq!(
                at["candidates"], false,
                "{look}: the candidates are shown with the finished pictures: {at}"
            );
            let cells = at["cells"].as_array().unwrap();
            assert_eq!(cells.len(), FINALS, "{look}: {at}");
            let list = numbers(&at["list"]);
            // the last asked for first: the squares, then the landscape picture; each as high
            // as asked and of its shape, or as wide as the list where that is narrower
            for (at_, cell) in cells.iter().enumerate() {
                let shape = if at_ < DRAWN {
                    1.0
                } else {
                    f64::from(WIDE.0) / f64::from(WIDE.1)
                };
                let wide = (asked * shape).min(list[1] - list[0]);
                let cell = numbers(cell);
                assert!(
                    near(cell[2], wide) && near(cell[3], wide / shape),
                    "{look}: a finished picture is not {wide} wide, of its shape: {at}"
                );
                assert!(
                    cell[0] >= list[0] - 0.5 && cell[0] + cell[2] <= list[1] + 0.5,
                    "{look}: a finished picture leaves its list: {at}"
                );
            }
            click(&page, "[role=radiogroup] [role=radio]", "M").await;
        }
    }
}

/// A point of the window on the finished picture at `arguments[0]` of the shelf, at the corner
/// of what the window shows of it that is furthest right and down, once it is brought into the
/// window.
const CORNER_JS: &str = "
const cell = document.querySelectorAll('[data-region=finals] [data-cell]')[arguments[0]];
cell.scrollIntoView({block: 'end', inline: 'nearest'});
const at = cell.getBoundingClientRect();
const x = Math.floor(Math.min(at.right, innerWidth)) - 3;
const y = Math.floor(Math.min(at.bottom, innerHeight)) - 3;
return document.elementFromPoint(x, y)?.closest('[data-cell]') === cell ? [x, y] : null;";

/// Where the menu of a picture lies in the window, how much room it leaves at the window's
/// right and bottom, whether its choices scroll within it, and how wide the page is.
const MENU_AT_JS: &str = "
const menu = document.querySelector('[role=menu]');
if (!menu) return null;
const at = menu.getBoundingClientRect();
return {
  box: [at.left, at.top, innerWidth - at.right, innerHeight - at.bottom],
  end: [at.right, at.bottom],
  scrolls: menu.scrollHeight > menu.clientHeight,
  pageWidth: document.documentElement.scrollWidth,
};";

/// Presses the other button of the pointer at the corner of the finished picture at `index`
/// of the shelf; answers the point pressed, and where the menu that opens lies. The menu is
/// closed again.
async fn menu_at_the_corner(page: &Page, index: usize) -> ((f64, f64), Value) {
    let point = numbers(&page.settled(CORNER_JS, json!([index])).await);
    page.pointer(&[
        json!({"type": "pointerMove", "x": point[0], "y": point[1]}),
        json!({"type": "pointerDown", "button": 2}),
        json!({"type": "pointerUp", "button": 2}),
    ])
    .await;
    page.until(
        "the menu of the picture opens with the keys in it",
        "return document.querySelector('[role=menu]')?.contains(document.activeElement);",
        Value::Null,
    )
    .await;
    let at = page.settled(MENU_AT_JS, Value::Null).await;
    page.keys(&[ESCAPE]).await;
    page.until(
        "the menu closes, the keys back on its picture",
        "return !document.querySelector('[role=menu]') \
            && document.activeElement?.matches('[data-region=finals] [data-cell]');",
        Value::Null,
    )
    .await;
    ((point[0], point[1]), at)
}

/// The menu leaves 8 at each edge of the window, and the page as wide as the window.
fn assert_menu_within(at: &Value, width: u32, look: &str) {
    assert!(
        numbers(&at["box"]).iter().all(|room| *room >= 8.0 - 0.01),
        "{look}: the menu does not keep clear of the edges of the window: {at}"
    );
    assert_eq!(
        at["pageWidth"], width,
        "{look}: the page is wider than the window: {at}"
    );
}

async fn menu_of_a_picture(page: Arc<Page>, server: Arc<Server>) {
    // the square furthest right, and the landscape picture under the squares
    page.look("dark", 1280, 720).await;
    open_shelf(&page, &server).await;
    let ((x, _), at) = menu_at_the_corner(&page, DRAWN - 1).await;
    assert_menu_within(&at, 1280, "at the right edge");
    assert!(
        x > 1280.0 - 200.0 && near(numbers(&at["end"])[0], x),
        "the menu does not open back from a pointer at the right edge ({x}): {at}"
    );
    let ((_, y), at) = menu_at_the_corner(&page, FINALS - 1).await;
    assert_menu_within(&at, 1280, "at the bottom edge");
    assert!(
        near(numbers(&at["end"])[1], y) && at["scrolls"] == false,
        "the menu does not open up from a pointer it has no room below ({y}): {at}"
    );

    // a window with room on no side of the pointer: within it, as high as it lets the menu be
    for (width, height) in [(320, 360), (1280, 360)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open_shelf(&page, &server).await;
        let (_, at) = menu_at_the_corner(&page, FINALS - 1).await;
        assert_menu_within(&at, width, &look);
        let room = numbers(&at["box"]);
        assert!(
            near(room[1], 8.0) && near(room[3], 8.0) && at["scrolls"] == true,
            "{look}: the menu is not as high as the window, scrolling within: {at}"
        );
    }
}

/// The cell in focus: its region, and its index among the cells of its grid; where the dialog
/// lies, and its picture.
const FOCUS_JS: &str = "
const active = document.activeElement;
const grid = active.closest('.cells');
const dialog = document.querySelector('[role=dialog]');
const at = dialog?.getBoundingClientRect();
const picture = dialog?.querySelector('img');
return {
  region: active.closest('[data-region]')?.dataset.region ?? null,
  focused: grid ? [...grid.querySelectorAll('[data-cell]')].indexOf(active) : null,
  title: dialog?.getAttribute('aria-label') ?? null,
  dialog: at ? [at.left, innerWidth - at.right, at.top, innerHeight - at.bottom] : null,
  picture: picture ? [picture.getBoundingClientRect().width, picture.naturalWidth] : null,
  pageWidth: document.documentElement.scrollWidth,
};";

/// Standard DOM key names for non-character keys sent over CDP.
const LEFT: &str = "ArrowLeft";
const RIGHT: &str = "ArrowRight";
const DOWN: &str = "ArrowDown";
const ENTER: &str = "Enter";
const ESCAPE: &str = "Escape";
const TAB: &str = "Tab";
const SHIFT: &str = "Shift";

async fn keys_in_the_grid(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (375, 812)] {
        let look = format!("{width}x{height}");
        page.look("dark", width, height).await;
        open(&page, &server).await;
        // as many to a row as the grid lays out
        let columns = page
            .js(
                "const cells = [...document.querySelectorAll('[data-gacha]')[0].querySelectorAll('[data-cell]')]; \
                 cells[0].focus(); \
                 const top = cells[0].getBoundingClientRect().top; \
                 return cells.filter((cell) => Math.abs(cell.getBoundingClientRect().top - top) < 1).length;",
                Value::Null,
            )
            .await;
        assert!(
            columns
                .as_u64()
                .is_some_and(|n| (2..CANDIDATES as u64).contains(&n)),
            "{look}: the squares do not stand in rows of several: {columns}"
        );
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
        let own = if width >= 768 { 384.0 } else { picture[0] };
        assert!(
            near(picture[1], 384.0)
                && near(picture[0], own)
                && picture[0] <= f64::from(width) - 32.0,
            "{look}: the draft is not shown at its own size where it fits: {at}"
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

    // the finished pictures, in their rows: the landscape one stands under the squares
    page.look("dark", 1280, 720).await;
    open_shelf(&page, &server).await;
    page.js(
        "document.querySelector('[data-region=finals] [data-cell]').focus();",
        Value::Null,
    )
    .await;
    page.keys(&["l"]).await;
    let at = page.js(FOCUS_JS, Value::Null).await;
    assert_eq!(
        (&at["region"], &at["focused"]),
        (&json!("finals"), &json!(1)),
        "right is not the next finished picture: {at}"
    );
    page.keys(&[DOWN]).await;
    let at = page.js(FOCUS_JS, Value::Null).await;
    assert_eq!(at["focused"], FINALS - 1, "down is not the row below: {at}");
}

/// Where what holds the keys lies against the band at the top and the bottom of the window.
const CLEAR_JS: &str = "
const active = document.activeElement;
if (active === document.body) return {left: true};
const at = active.getBoundingClientRect();
const band = document.querySelector('[data-band]');
const below = active.closest('[data-band], nav.rail') ? 0 : band.getBoundingClientRect().bottom;
return {
  what: active.tagName + ' ' + (active.getAttribute('aria-label') ?? active.textContent.trim().slice(0, 20)),
  clear: [at.top - below, innerHeight - at.bottom],
};";

async fn focus_clear_of_the_band(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (768, 1024), (375, 812)] {
        page.look("dark", width, height).await;
        open(&page, &server).await;
        // from the bottom of the page up, and from the top down
        page.js(
            "const cells = document.querySelectorAll('[data-gacha]:last-of-type [data-cell]'); \
             cells[cells.length - 1].focus(); window.scrollTo(0, document.documentElement.scrollHeight);",
            Value::Null,
        )
        .await;
        for (way, keys) in [("up", &[SHIFT, TAB][..]), ("down", &[TAB][..])] {
            for step in 0..24 {
                if way == "up" {
                    page.chord(keys).await;
                } else {
                    page.keys(keys).await;
                }
                let at = page.js(CLEAR_JS, Value::Null).await;
                if at["left"] == true {
                    // past the first control or the last: out of the page
                    break;
                }
                let clear = numbers(&at["clear"]);
                assert!(
                    clear[0] >= 0.0 && clear[1] >= 0.0,
                    "{width}x{height}, {way} {step}: what holds the keys is out of view: {at}"
                );
            }
        }
    }
}

async fn held_enter(page: Arc<Page>, server: Arc<Server>) {
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    // the second landscape candidate: drawn, and no finished picture asked for
    let id = page
        .js(
            "const cell = document.querySelectorAll('[data-gacha]')[1].querySelectorAll('[data-cell]')[1]; \
             cell.focus(); return Number(cell.dataset.id);",
            Value::Null,
        )
        .await;
    page.hold(("Enter", "Enter", 13, "\r"), 8).await;
    page.until(
        "the candidate opens",
        "return document.querySelector('[role=dialog]')?.getAttribute('aria-label') === '候補 2/3';",
        Value::Null,
    )
    .await;
    // what a held Enter would press is not pressed: nothing is asked for
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let finals = until(&server, "/api/finals", |_| true).await;
    let asked: Vec<&Value> = finals["finals"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["candidate"] == id)
        .collect();
    assert!(
        asked.is_empty(),
        "a held Enter asked for a finished picture: {asked:?}"
    );
    page.keys(&[ESCAPE]).await;
}

/// Where the finished picture, its frame and its controls lie in the window.
const FINAL_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const holder = document.querySelector('[role=dialog]');
const dialog = box(holder);
const frame = document.querySelector('[role=dialog] .frame');
const picture = box(frame.querySelector('img'));
const controls = box(document.querySelector('[role=dialog] .controls'));
const whole = document.querySelector('[role=dialog] button[aria-label=原寸]');
return {
  dialog: [dialog.left, innerWidth - dialog.right, dialog.top, innerHeight - dialog.bottom],
  picture: [picture.width, picture.height, picture.top],
  controls: [controls.top, controls.bottom, controls.left, controls.right],
  whole: [box(whole).top, innerHeight - box(whole).bottom],
  frame: [frame.scrollWidth, frame.clientWidth, frame.scrollHeight, frame.clientHeight],
  beside: document.querySelector('[role=dialog] .final-viewer').classList.contains('beside'),
  scrolls: holder.scrollHeight - holder.clientHeight,
  pageWidth: document.documentElement.scrollWidth,
  // the rows the controls above the picture take
  rows: new Set([...document.querySelectorAll('[role=dialog] .actions :is(button, a)')]
    .filter((one) => one.offsetParent !== null && !one.closest('#use-choices'))
    .map((one) => Math.round(box(one).top))).size,
};";

async fn final_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    // (window, which finished picture: 0 a square, FINALS - 1 the landscape one, beside, the
    // least share of its own size it is shown at)
    for (width, height, which, beside, share) in [
        (1280, 720, 0, true, (720.0 * 0.8 - 84.0) / 1024.0 - 0.01),
        (1280, 720, FINALS - 1, true, 0.6),
        (1280, 800, 0, true, 0.5),
        (1440, 900, FINALS - 1, true, 0.6),
        (768, 1024, FINALS - 1, false, 0.5),
        (375, 812, 0, false, 0.29),
        // a low one: the controls, in two rows, leave the picture as wide as the dialog
        (375, 640, 0, false, 0.29),
    ] {
        let look = format!("{width}x{height} picture {which}");
        page.look("dark", width, height).await;
        open_shelf(&page, &server).await;
        page.js(
            "document.querySelectorAll('[data-region=finals] [data-cell]')[arguments[0]].click();",
            json!([which]),
        )
        .await;
        page.until(
            "the finished picture is shown",
            "return document.querySelector('[role=dialog] .frame img')?.complete \
                && document.querySelector('[role=dialog] .frame img').naturalWidth > 0;",
            Value::Null,
        )
        .await;
        // the viewer lays the picture out again once it is told how high its controls are
        let at = page.settled(FINAL_JS, Value::Null).await;
        assert_eq!(at["beside"], beside, "{look}: {at}");
        let own = if which == 0 {
            1024.0
        } else {
            f64::from(WIDE.0)
        };
        let picture = numbers(&at["picture"]);
        assert!(
            picture[0] / own >= share,
            "{look}: the picture is shown at less than {share} of its size: {at}"
        );
        assert!(
            at["rows"].as_u64().is_some_and(|rows| rows <= 2),
            "{look}: the controls take more than two rows: {at}"
        );
        let dialog = numbers(&at["dialog"]);
        assert!(
            near(dialog[0], dialog[1]) && dialog[0] >= 16.0 && dialog[2] >= 0.0 && dialog[3] >= 0.0,
            "{look}: the viewer is not in the middle of the window: {at}"
        );
        if beside {
            assert_eq!(
                at["scrolls"], 0,
                "{look}: the viewer scrolls a picture fitted to it: {at}"
            );
        }
        let controls = numbers(&at["controls"]);
        if !beside {
            assert!(
                controls[1] <= picture[2],
                "{look}: the controls are not above the picture: {at}"
            );
            // however many rows the controls take, the picture is seen whole without scrolling
            assert!(
                picture[2] + picture[1] <= f64::from(height) - dialog[3] + 0.5,
                "{look}: the picture goes below the viewer: {at}"
            );
        }
        assert_eq!(at["pageWidth"], width, "{look}: {at}");

        page.until(
            "the picture is asked for at its own size",
            "const whole = document.querySelector('[role=dialog] button[aria-label=原寸]'); \
             whole?.click(); \
             return whole !== null;",
            Value::Null,
        )
        .await;
        let at = page.settled(FINAL_JS, Value::Null).await;
        let picture = numbers(&at["picture"]);
        assert!(near(picture[0], own), "{look}: not at its own size: {at}");
        let frame = numbers(&at["frame"]);
        assert!(
            frame[2] > frame[3],
            "{look}: the frame does not scroll over the picture: {at}"
        );
        let whole = numbers(&at["whole"]);
        assert!(
            whole[0] >= 0.0 && whole[1] >= 0.0,
            "{look}: the controls are out of view at its own size: {at}"
        );
        page.keys(&[ESCAPE]).await;
    }
}

/// Geometry and state of the fullscreen viewing overlay.
const FULLSCREEN_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const overlay = document.querySelector('[data-fullscreen-viewer]');
if (!overlay) return null;
const area = box(overlay);
const img = overlay.querySelector('img');
const pic = img ? box(img) : null;
const exit = overlay.querySelector('[data-fullscreen-exit]');
const exitBox = exit ? box(exit) : null;
return {
  overlay: [area.left, area.top, area.width, area.height],
  background: getComputedStyle(overlay).backgroundColor,
  picture: pic ? [pic.left, innerWidth - pic.right, pic.top, innerHeight - pic.bottom, pic.width, pic.height] : null,
  src: img?.getAttribute('src') ?? null,
  exit: exitBox ? [exitBox.top, innerWidth - exitBox.right, exitBox.width, exitBox.height] : null,
  exitOpacity: exit ? Number(getComputedStyle(exit).opacity) : null,
  buttons: overlay.querySelectorAll('button').length,
  pageWidth: document.documentElement.scrollWidth,
};";

async fn fullscreen_viewer_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height, theme, background) in [
        (1280, 720, "dark", SUMI),
        (1440, 900, "light", KINARI),
        (375, 812, "dark", SUMI),
    ] {
        check_fullscreen_in_window(&page, &server, width, height, theme, background).await;
    }
}

async fn pointer_click_selector(page: &Page, selector: &str) {
    let spot = page
        .js(
            "const el = document.querySelector(arguments[0]); \
             const at = el.getBoundingClientRect(); \
             return [Math.round(at.left + at.width / 2), Math.round(at.top + at.height / 2)];",
            json!([selector]),
        )
        .await;
    page.pointer(&[
        json!({"type": "pointerMove", "x": spot[0], "y": spot[1]}),
        json!({"type": "pointerDown", "button": 0}),
        json!({"type": "pointerUp", "button": 0}),
        json!({"type": "pointerMove", "x": 0, "y": 0}),
    ])
    .await;
}

async fn check_fullscreen_in_window(
    page: &Page,
    server: &Server,
    width: u32,
    height: u32,
    theme: &str,
    background: &str,
) {
    let look = format!("{width}x{height} {theme}");
    page.look(theme, width, height).await;
    open_shelf(page, server).await;
    page.js(
        "document.querySelectorAll('[data-region=finals] [data-cell]')[0].click();",
        Value::Null,
    )
    .await;
    page.until(
        "the finished picture is shown in the normal viewer",
        "const img = document.querySelector('[role=dialog] .frame img'); \
         return Boolean(img?.complete && img.naturalWidth > 0);",
        Value::Null,
    )
    .await;
    let normal = page.settled(FINAL_JS, Value::Null).await;
    let normal_w = numbers(&normal["picture"])[0];

    pointer_click_selector(page, "[role=dialog] button[data-fullscreen-enter]").await;
    page.until(
        "the fullscreen overlay renders the picture",
        "const img = document.querySelector('[data-fullscreen-viewer] img'); \
         return Boolean(img?.complete && img.naturalWidth > 0);",
        Value::Null,
    )
    .await;
    let fs = page.settled(FULLSCREEN_JS, Value::Null).await;
    assert_fullscreen_layout(&look, &fs, width, height, background, normal_w);
    check_fullscreen_exit_visibility(page).await;
    check_fullscreen_stepping(page, &look, &fs, width, height).await;
    check_fullscreen_exit(page, &look).await;
}

fn assert_fullscreen_layout(
    look: &str,
    fs: &Value,
    width: u32,
    height: u32,
    background: &str,
    normal_w: f64,
) {
    assert_eq!(fs["background"], background, "{look}: {fs}");
    assert_eq!(fs["buttons"], 1, "{look}: {fs}");
    assert_eq!(fs["pageWidth"], width, "{look}: {fs}");
    let overlay = numbers(&fs["overlay"]);
    assert!(
        near(overlay[0], 0.0)
            && near(overlay[1], 0.0)
            && near(overlay[2], f64::from(width))
            && near(overlay[3], f64::from(height)),
        "{look}: overlay does not fill viewport: {fs}"
    );
    let pic = numbers(&fs["picture"]);
    let expected_side = f64::from(width.min(height));
    assert!(
        near(pic[0], pic[1]) && near(pic[2], pic[3]),
        "{look}: picture is not centered: {fs}"
    );
    assert!(
        near(pic[4], expected_side) && near(pic[5], expected_side),
        "{look}: square picture is not maximized to viewport: {fs}"
    );
    assert!(
        pic[4] > normal_w,
        "{look}: fullscreen picture ({}) is not larger than normal viewer ({normal_w}): {fs}",
        pic[4]
    );
    let exit = numbers(&fs["exit"]);
    assert!(
        exit[0] >= 8.0
            && exit[0] <= 24.0
            && exit[1] >= 8.0
            && exit[1] <= 24.0
            && near(exit[2], 36.0)
            && near(exit[3], 36.0),
        "{look}: exit button is not placed cleanly in top-right corner: {fs}"
    );
    let exit_opacity = fs["exitOpacity"].as_f64().unwrap();
    assert!(
        exit_opacity < 0.7 && exit_opacity > 0.2,
        "{look}: exit button should be semi-transparent when resting: {fs}"
    );
}

async fn check_fullscreen_exit_visibility(page: &Page) {
    let exit_spot = page
        .js(
            "const btn = document.querySelector('[data-fullscreen-exit]'); \
             const at = btn.getBoundingClientRect(); \
             return [Math.round(at.left + at.width / 2), Math.round(at.top + at.height / 2)];",
            Value::Null,
        )
        .await;
    page.pointer(&[json!({"type": "pointerMove", "x": exit_spot[0], "y": exit_spot[1]})])
        .await;
    page.until(
        "exit button becomes fully visible on hover",
        "const btn = document.querySelector('[data-fullscreen-exit]'); \
         return Number(getComputedStyle(btn).opacity) >= 0.99;",
        Value::Null,
    )
    .await;
    page.pointer(&[json!({"type": "pointerMove", "x": 0, "y": 0})])
        .await;
    page.until(
        "exit button returns to semi-transparent when pointer leaves",
        "const btn = document.querySelector('[data-fullscreen-exit]'); \
         return Number(getComputedStyle(btn).opacity) <= 0.5;",
        Value::Null,
    )
    .await;
    page.keys(&[TAB]).await;
    page.until(
        "exit button becomes fully visible on keyboard focus",
        "const btn = document.querySelector('[data-fullscreen-exit]'); \
         return document.activeElement === btn && Number(getComputedStyle(btn).opacity) >= 0.99;",
        Value::Null,
    )
    .await;
}

async fn check_fullscreen_stepping(page: &Page, look: &str, fs: &Value, width: u32, height: u32) {
    let src0 = fs["src"].as_str().unwrap().to_string();
    page.keys(&[RIGHT]).await;
    page.until(
        "Right arrow moves to next picture in fullscreen",
        "const img = document.querySelector('[data-fullscreen-viewer] img'); \
         return Boolean(img && img.getAttribute('src') !== arguments[0] && img.complete && img.naturalWidth > 0);",
        json!([src0]),
    )
    .await;
    let fs_next = page.settled(FULLSCREEN_JS, Value::Null).await;
    assert_ne!(fs_next["src"], src0, "{look}: {fs_next}");

    page.keys(&[LEFT]).await;
    page.until(
        "Left arrow returns to first picture in fullscreen",
        "const img = document.querySelector('[data-fullscreen-viewer] img'); \
         return Boolean(img && img.getAttribute('src') === arguments[0] && img.complete && img.naturalWidth > 0);",
        json!([src0]),
    )
    .await;

    if width == 1280 {
        for _ in 0..(FINALS - 1) {
            page.keys(&[RIGHT]).await;
        }
        page.until(
            "landscape picture is loaded in fullscreen",
            "const img = document.querySelector('[data-fullscreen-viewer] img'); \
             return Boolean(img?.complete && img.naturalWidth === arguments[0]);",
            json!([WIDE.0]),
        )
        .await;
        let fs_wide = page.settled(FULLSCREEN_JS, Value::Null).await;
        let wpic = numbers(&fs_wide["picture"]);
        let expected_h = f64::from(height);
        let expected_w = expected_h * f64::from(WIDE.0) / f64::from(WIDE.1);
        assert!(
            near(wpic[4], expected_w) && near(wpic[5], expected_h),
            "{look}: landscape picture not maximized cleanly: {fs_wide}"
        );
    }
}

async fn check_fullscreen_exit(page: &Page, look: &str) {
    let viewer_state = "return { \
        viewer: document.querySelector('[role=dialog] .final-viewer') !== null, \
        focusedEnter: document.activeElement === document.querySelector('[role=dialog] button[data-fullscreen-enter]'), \
    };";

    page.keys(&[ESCAPE]).await;
    page.until(
        "Escape closes fullscreen overlay",
        "return document.querySelector('[data-fullscreen-viewer]') === null;",
        Value::Null,
    )
    .await;
    let after_esc = page.js(viewer_state, Value::Null).await;
    assert_eq!(after_esc["viewer"], true, "{look}: {after_esc}");
    assert_eq!(after_esc["focusedEnter"], true, "{look}: {after_esc}");

    pointer_click_selector(page, "[role=dialog] button[data-fullscreen-enter]").await;
    page.until(
        "fullscreen overlay opens again",
        "return document.querySelector('[data-fullscreen-viewer] [data-fullscreen-exit]') !== null;",
        Value::Null,
    )
    .await;
    pointer_click_selector(page, "[data-fullscreen-exit]").await;
    page.until(
        "clicking exit button closes fullscreen overlay",
        "return document.querySelector('[data-fullscreen-viewer]') === null;",
        Value::Null,
    )
    .await;
    let after_click = page.js(viewer_state, Value::Null).await;
    assert_eq!(after_click["viewer"], true, "{look}: {after_click}");
    assert_eq!(after_click["focusedEnter"], true, "{look}: {after_click}");

    page.keys(&[ESCAPE]).await;
    page.until(
        "second Escape closes normal viewer",
        "return document.querySelector('[role=dialog]') === null;",
        Value::Null,
    )
    .await;
}

/// Where the column of the settings lies in what the rail leaves of the window, and its
/// sections; how wide the page is.
const SETTINGS_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const column = box(document.querySelector('div.settings'));
const frame = box(document.querySelector('.frame'));
const sections = [...document.querySelectorAll('div.settings section')].map((part) => {
  const at = box(part);
  return [at.left, at.right];
});
return {
  pageWidth: document.documentElement.scrollWidth,
  column: [column.left - frame.left, frame.right - column.right, column.width, column.left, column.right],
  sections,
  standing: document.querySelector('[data-standing]')?.dataset.standing ?? null,
  background: getComputedStyle(document.body).backgroundColor,
};";

async fn settings_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    let opened = "return document.querySelector('[data-screen=settings] h1') \
        && document.querySelector('[data-standing]') \
        && document.querySelector('[data-override]');";
    for (width, height) in [
        (1440, 900),
        (1280, 720),
        (768, 1024),
        (375, 812),
        (320, 640),
    ] {
        for (theme, background) in [("dark", SUMI), ("light", KINARI)] {
            let look = format!("{width}x{height} {theme}");
            page.look(theme, width, height).await;
            // a reload of the path of the settings opens them again
            page.open(&server.url("/settings")).await;
            page.until("the settings open with what they hold", opened, Value::Null)
                .await;
            let at = page.js(SETTINGS_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            assert_eq!(at["background"], background, "{look}: {at}");
            assert_eq!(at["standing"], "none", "{look}: {at}");
            let column = numbers(&at["column"]);
            assert!(
                near(column[0], column[1]) && column[0] >= 12.0 && column[2] <= 720.0 + 0.5,
                "{look}: the settings are not one column of at most 720px in the middle: {at}"
            );
            for section in at["sections"].as_array().unwrap() {
                let section = numbers(section);
                assert!(
                    near(section[0], column[3]) && near(section[1], column[4]),
                    "{look}: a section does not span the column: {at}"
                );
            }
        }
    }
    // from the gachas by the rail, and back by the browser's Back
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    page.js(
        "document.querySelector('nav.rail a[href=\"/settings\"]').click();",
        Value::Null,
    )
    .await;
    page.until("the settings open", opened, Value::Null).await;
    assert_eq!(
        page.js("return location.pathname;", Value::Null).await,
        "/settings",
        "the settings are not at a path of their own"
    );
    page.back().await;
    page.until(
        "Back goes to the gachas",
        "return location.pathname === '/' && document.querySelector('main')?.dataset.screen === 'gacha' \
            && document.querySelector('[data-region=candidates] [data-cell]');",
        Value::Null,
    )
    .await;
}

/// Where the screen `name` (no desk) lies in what the rail leaves of the window, where the
/// middles of what the row at its head holds are, and how wide the page is. Null until the
/// screen is shown with what it reads, and with `needs` in it when that is asked for.
const SCREEN_JS: &str = "
const [name, needs] = arguments;
const main = document.querySelector('main');
const screen = main?.querySelector('.screen');
if (main?.dataset.screen !== name || !screen || main.querySelector('.msg .spinner')) return null;
if (needs !== null && !main.querySelector(needs)) return null;
const box = (element) => element.getBoundingClientRect();
const frame = box(document.querySelector('.frame'));
const at = box(screen);
const middles = [...screen.querySelector('.screen-bar').children].map((one) => {
  const its = box(one);
  return its.top + its.height / 2;
});
return {
  pageWidth: document.documentElement.scrollWidth,
  column: [at.left - frame.left, frame.right - at.right, at.width],
  bar: [Math.min(...middles), Math.max(...middles)],
  background: getComputedStyle(document.body).backgroundColor,
};";

async fn screens_in_window(page: &Page, server: &Server, width: u32, height: u32) {
    // each screen, what it must hold before it is measured, and whether its pictures take the
    // width of the window
    let screens = [
        ("shelf", Some("[data-region=finals] [data-cell]"), true),
        ("album", None, true),
        ("inbox", None, false),
        ("characters", None, false),
        ("loras", None, false),
        ("sets", Some("[data-set]"), false),
        ("templates", None, false),
    ];
    for (name, needs, across) in screens {
        page.look("dark", width, height).await;
        page.open(&server.url(&format!("/{name}"))).await;
        page.until(
            &format!("the screen {name} opens with what it holds"),
            SCREEN_JS,
            json!([name, needs]),
        )
        .await;
        // the three parts of the templates, each in its turn
        let parts: &[&str] = if name == "templates" {
            &["型", "流れ", "実行履歴"]
        } else {
            &[""]
        };
        for part in parts {
            if !part.is_empty() {
                click(page, "[data-screen=templates] [role=tab]", part).await;
            }
            for (theme, background) in [("dark", SUMI), ("light", KINARI)] {
                let look = format!("{name} {part} {width}x{height} {theme}");
                page.look(theme, width, height).await;
                let at = page.settled(SCREEN_JS, json!([name, needs])).await;
                assert_eq!(
                    at["pageWidth"], width,
                    "{look}: the page is wider than the window: {at}"
                );
                assert_eq!(at["background"], background, "{look}: {at}");
                let column = numbers(&at["column"]);
                if across {
                    assert!(
                        near(column[0], column[1]) && column[0] <= 16.0 + 0.5,
                        "{look}: the pictures do not take the width of the window: {at}"
                    );
                } else {
                    assert!(
                        near(column[0], column[1]) && column[0] >= 12.0 && column[2] <= 720.0 + 0.5,
                        "{look}: the screen is not one column of at most 720px in the middle: {at}"
                    );
                }
                let bar = numbers(&at["bar"]);
                assert!(
                    width < 768 || near(bar[0], bar[1]),
                    "{look}: the row at the head of the screen is not one line: {at}"
                );
            }
        }
    }
}

async fn screens_1440x900(page: Arc<Page>, server: Arc<Server>) {
    screens_in_window(&page, &server, 1440, 900).await;
}

async fn screens_1280x720(page: Arc<Page>, server: Arc<Server>) {
    screens_in_window(&page, &server, 1280, 720).await;
}

async fn screens_768x1024(page: Arc<Page>, server: Arc<Server>) {
    screens_in_window(&page, &server, 768, 1024).await;
}

async fn screens_375x812(page: Arc<Page>, server: Arc<Server>) {
    screens_in_window(&page, &server, 375, 812).await;
}

async fn screens_320x640(page: Arc<Page>, server: Arc<Server>) {
    screens_in_window(&page, &server, 320, 640).await;
}

/// Where the list of the candidates lies against the prompt field, the line of its caret and
/// the window, once it has stayed where it is between two looks. The line of the caret is told
/// by the browser's own wrapping: a copy of the field as wide, holding the text up to a place,
/// is as high as the lines up to there.
const LIST_JS: &str = "
const [start, id] = arguments;
const list = document.getElementById(`${id}-candidates`);
if (!list || list.style.visibility === 'hidden') return null;
const field = document.getElementById(id);
const style = getComputedStyle(field);
const line = parseFloat(style.lineHeight);
const pads = parseFloat(style.paddingTop) + parseFloat(style.paddingBottom);
const copy = field.cloneNode();
Object.assign(copy.style, {position: 'absolute', visibility: 'hidden', height: '0px',
  minHeight: '0px', width: field.offsetWidth + 'px'});
document.body.append(copy);
const lines = (to) => {
  copy.value = field.value.slice(0, to);
  return Math.max(1, Math.round((copy.scrollHeight - pads) / line));
};
const caretLine = lines(field.selectionStart);
const startLine = lines(start + 1);
copy.remove();
const box = field.getBoundingClientRect();
const top = box.top + field.clientTop + parseFloat(style.paddingTop) - field.scrollTop;
const at = list.getBoundingClientRect();
const now = {
  list: [at.left, at.top, at.right, at.bottom],
  field: [box.left, box.top, box.right, box.bottom],
  caret: [top + (caretLine - 1) * line, top + caretLine * line],
  lineStart: box.left + field.clientLeft + parseFloat(style.paddingLeft),
  lines: [startLine, caretLine],
  window: [innerWidth, innerHeight],
  pageWidth: document.documentElement.scrollWidth,
};
const told = JSON.stringify(now);
if (window.listSeen !== told) { window.listSeen = told; return null; }
return now;";

/// The keys that write `before` in a prompt field, then `item` as an item of its own.
fn typed_after(before: &str, item: &str) -> Vec<String> {
    let key = |c: char| {
        if c == '\n' {
            ENTER.to_owned()
        } else {
            c.to_string()
        }
    };
    let mut keys: Vec<String> = before.chars().map(key).collect();
    if !before.is_empty() && !before.ends_with('\n') {
        keys.extend([",", " "].map(str::to_owned));
    }
    keys.extend(item.chars().map(key));
    keys
}

/// Asserts the list of the candidates, as `LIST_JS` tells it, lies within the window and where
/// `case` has it: under the line of the caret, or over it, never on it.
fn assert_by_the_caret(at: &Value, width: u32, case: &str, look: &str) {
    let (list, caret, window) = (
        numbers(&at["list"]),
        numbers(&at["caret"]),
        numbers(&at["window"]),
    );
    assert!(
        list[0] >= 8.0 - 0.5
            && list[2] <= window[0] - 8.0 + 0.5
            && list[1] >= 8.0 - 0.5
            && list[3] <= window[1] - 8.0 + 0.5,
        "{look}: the list leaves the window: {at}"
    );
    assert_eq!(
        at["pageWidth"], width,
        "{look}: the list widens the page: {at}"
    );
    let below = list[1] >= caret[1] - 0.5 && list[1] <= caret[1] + 8.0;
    let above = list[3] <= caret[0] + 0.5 && list[3] >= caret[0] - 8.0;
    match case {
        "over the caret" => {
            assert!(above, "{look}: the list is not over the caret's line: {at}");
        }
        "a low window" | "in a dialog" => assert!(
            below || above,
            "{look}: the list is not by the caret's line: {at}"
        ),
        _ => assert!(
            below,
            "{look}: the list is not under the caret's line: {at}"
        ),
    }
    if case == "an item that wraps" {
        assert_eq!(
            at["lines"],
            json!([1, 2]),
            "{look}: the item does not wrap onto the caret's line: {at}"
        );
        // the item goes on from the line before: on the caret's line it begins at its start,
        // where the window leaves the list room
        let room = window[0] - 8.0 - (list[2] - list[0]);
        let start = at["lineStart"].as_f64().unwrap().max(8.0).min(room);
        assert!(
            (list[0] - start).abs() < 1.0,
            "{look}: the list is not from the start of the caret's line: {at}"
        );
    }
}

async fn candidates_by_the_caret(page: Arc<Page>, server: Arc<Server>) {
    const VALUE_JS: &str = "const field = document.querySelector('#positive'); \
        return [field.value, field.selectionStart, field.selectionEnd];";
    // (window, what is written before, the item typed, where the field is, the case)
    for (width, height, before, item, block, case) in [
        (1280, 720, "", "sea", "center", "the first line"),
        (375, 812, "", "sea", "center", "the first line"),
        (
            375,
            812,
            "a lighthouse on a cliff, waves",
            "sea",
            "center",
            "the right edge",
        ),
        (
            375,
            812,
            "a quiet harbour, sunset, cloud",
            "lighthouse on a cliff by the sea at",
            "center",
            "an item that wraps",
        ),
        (
            1280,
            720,
            "a quiet harbour, sunset, cloud",
            "lighthouse on a cliff by the sea at dusk",
            "center",
            "an item that wraps",
        ),
        (
            375,
            812,
            "one\ntwo\nthree\nfour\nfive\nsix\n",
            "sea",
            "center",
            "a field scrolled",
        ),
        // the caret low in a short window: more room over its line than under it
        (375, 420, "one\ntwo\n", "sea", "nearest", "over the caret"),
        // neither side holds the whole list
        (1280, 420, "one\n", "sea", "center", "a low window"),
    ] {
        let look = format!("{width}x{height}, {case}");
        page.look("dark", width, height).await;
        open(&page, &server).await;
        page.js(
            "const field = document.querySelector('#positive'); field.focus(); \
             field.scrollIntoView({block: arguments[0]}); window.listSeen = null;",
            json!([block]),
        )
        .await;
        let keys = typed_after(before, item);
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        page.keys(&keys).await;
        let start = keys.len() - item.chars().count();
        let at = page
            .until(
                "the candidates open and stay",
                LIST_JS,
                json!([start, "positive"]),
            )
            .await;
        assert_by_the_caret(&at, width, case, &look);
        if case == "the first line" {
            // nothing is chosen: Tab takes the first, and the browser's undo takes it back,
            // leaving nothing selected to be typed over
            page.keys(&[TAB]).await;
            let chosen = page.js(VALUE_JS, Value::Null).await;
            assert_eq!(
                chosen,
                json!(["sunset, ocean, ", 15, 15]),
                "{look}: the set is not put in"
            );
            page.chord(&[CONTROL, "z"]).await;
            let undone = page.js(VALUE_JS, Value::Null).await;
            assert_eq!(
                undone,
                json!(["sea", 3, 3]),
                "{look}: the choice is not undone"
            );
            let open = page
                .js(
                    "return document.querySelector('#positive-candidates') !== null;",
                    Value::Null,
                )
                .await;
            assert_eq!(open, false, "{look}: an undo opens the list");
        }
        page.js(
            "const field = document.querySelector('#positive'); field.select(); \
             document.execCommand('delete');",
            Value::Null,
        )
        .await;
    }
}

async fn candidates_in_a_dialog(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (375, 812)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open(&page, &server).await;
        page.js("document.querySelector('#positive').focus();", Value::Null)
            .await;
        page.chord(&[CONTROL, "s"]).await;
        page.until(
            "the dialog of a set opens",
            "return document.activeElement?.id === 'set-label';",
            Value::Null,
        )
        .await;
        page.js("document.querySelector('#set-body').focus();", Value::Null)
            .await;
        page.keys(&["s", "e", "a"]).await;
        let at = page
            .until(
                "the candidates open and stay",
                LIST_JS,
                json!([0, "set-body"]),
            )
            .await;
        assert_by_the_caret(&at, width, "in a dialog", &look);
        let over = page
            .js(
                "const list = document.getElementById('set-body-candidates').getBoundingClientRect(); \
                 const top = document.elementFromPoint(list.left + 20, list.top + 20); \
                 return top?.closest('#set-body-candidates') !== null;",
                Value::Null,
            )
            .await;
        assert_eq!(over, true, "{look}: the list is under the dialog");
        page.keys(&[ESCAPE, ESCAPE]).await;
    }
}

/// Where what sends the form of the desk shown lies in the window, how far the page is
/// scrolled, and how many buttons the page shows as the one to press.
const SEND_JS: &str = "
const send = document.querySelector(arguments[0] + ' button[type=submit]')?.getBoundingClientRect();
if (send === undefined) return null;
return [send.top, send.bottom, innerHeight, scrollY,
  [...document.querySelectorAll('.btn.primary')].filter((one) => one.getClientRects().length > 0).length];";

async fn send_in_a_low_window(page: Arc<Page>, server: Arc<Server>) {
    page.look("light", 1280, 720).await;
    open(&page, &server).await;
    for (form, what) in [
        ("form.gacha-form", "the draw button"),
        ("form.edit-form", "what asks for an edit"),
    ] {
        let at = page
            .until(&format!("{what} is shown"), SEND_JS, json!([form]))
            .await;
        let at = numbers(&at);
        assert!(
            at[3] == 0.0 && at[0] >= 0.0 && at[1] <= at[2],
            "{what} is out of the window: {at:?}"
        );
        assert!(
            near(at[4], 1.0),
            "{what} is not the one button to press: {at:?}"
        );
        // the edits after the gachas
        page.js(
            "document.querySelector('nav.rail a[href=\"/edit\"]').click();",
            Value::Null,
        )
        .await;
    }
}

/// Where the controls named lie in the window (top, bottom), each also whether it is what is
/// seen at its middle (nothing over it, nor scrolled out of what holds it).
const SEEN_JS: &str = "
const [selector, texts] = arguments;
const found = texts.map((text) => [...document.querySelectorAll(selector)]
  .find((element) => element.textContent.trim().startsWith(text)));
if (found.some((one) => one === undefined)) return null;
return found.map((one) => {
  const box = one.getBoundingClientRect();
  const over = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
  return [box.top, box.bottom, innerHeight, scrollY, one.contains(over) ? 1 : 0];
});";

/// Asserts that each control told of by `SEEN_JS` is within the window, the page not scrolled,
/// and seen.
fn assert_seen(at: &Value, what: &str) {
    for one in at.as_array().unwrap() {
        let one = numbers(one);
        assert!(
            one[3] == 0.0 && one[0] >= 0.0 && one[1] <= one[2] && one[4] > 0.5,
            "{what} is not seen in the window: {at}"
        );
    }
}

/// The desk of the tests has no model that edits: the page is told each can be edited with.
const EDITING_JS: &str = "
const sent = window.fetch;
window.fetch = async (input, init) => {
  const answer = await sent(input, init);
  if (!String(input).includes('/api/models')) return answer;
  const told = await answer.json();
  told.models = told.models.map((model) => (model.pictures ?? 0) > 0
    ? {...model, available: true, missing: []} : model);
  return new Response(JSON.stringify(told),
    {status: 200, headers: {'content-type': 'application/json'}});
};";

/// The fields of the edit's form whose part seen is not what is found at its points (its
/// middle, and just within its top and its bottom), each with what is found there instead;
/// the part seen is what the window and every box that cuts it off leave of it.
const COVERED_JS: &str = "
const fields = { count: '#edit-count', seed: '#edit-seed', keep: '[data-keep-template]',
  sent: 'form.edit-form details.sent' };
const band = document.querySelector('[data-band]').getBoundingClientRect().bottom;
const wrong = [];
for (const [name, selector] of Object.entries(fields)) {
  const field = document.querySelector(selector);
  if (!field) return null;
  const box = field.getBoundingClientRect();
  let [top, bottom, left, right] = [Math.max(box.top, band), Math.min(box.bottom, innerHeight),
    Math.max(box.left, 0), Math.min(box.right, innerWidth)];
  for (let up = field.parentElement; up; up = up.parentElement) {
    if (getComputedStyle(up).overflowY === 'visible') continue;
    const cut = up.getBoundingClientRect();
    [top, bottom] = [Math.max(top, cut.top), Math.min(bottom, cut.bottom)];
    [left, right] = [Math.max(left, cut.left), Math.min(right, cut.right)];
  }
  if (bottom - top < 1 || right - left < 1) continue;
  const x = (left + right) / 2;
  for (const y of [(top + bottom) / 2, top + 1, bottom - 1]) {
    const found = document.elementFromPoint(x, y);
    if (!field.contains(found)) {
      wrong.push([name, Math.round(y), found?.tagName + ' ' + (found?.textContent ?? '').trim().slice(0, 12)]);
    }
  }
}
const send = document.querySelector('form.edit-form button[type=submit]').getBoundingClientRect();
return { wrong, send: [send.top, send.bottom, innerHeight] };";

async fn fields_clear_of_the_send(page: Arc<Page>, server: Arc<Server>) {
    let told = page.before_each_page(EDITING_JS).await;
    for (width, height) in [(1280, 720), (375, 812)] {
        page.look("light", width, height).await;
        page.open(&server.url("/edit")).await;
        page.until(
            "the edit's form",
            "return !!document.querySelector('form.edit-form details.also');",
            Value::Null,
        )
        .await;
        let mut states = vec!["none in, folded"];
        for state in ["none in, more models", "one in, told why not another"] {
            let at = page.settled(COVERED_JS, Value::Null).await;
            check_clear(&at, width, states.last().unwrap());
            if state == "none in, more models" {
                page.js(
                    "const also = document.querySelector('form.edit-form details.also'); \
                     also.open = true; also.querySelector('input[type=checkbox]').click();",
                    Value::Null,
                )
                .await;
            } else {
                // handed on twice: the second is refused, and why is told above the fields
                page.js(
                    "document.querySelector('[data-region=finals] [data-cell][data-state=done]').focus();",
                    Value::Null,
                )
                .await;
                page.keys(&["a"]).await;
                page.keys(&["a"]).await;
                page.until(
                    "why the picture is not taken is told",
                    "return !!document.querySelector('form.edit-form p.note');",
                    Value::Null,
                )
                .await;
            }
            states.push(state);
        }
        let at = page.settled(COVERED_JS, Value::Null).await;
        check_clear(&at, width, states.last().unwrap());
    }
    page.forget(told).await;
}

/// Of the box that scrolls named by the selector: which of its ends the cues show at (`[top,
/// bottom]`, each 1 when its cue is seen), and where they lie against its edges.
const CUES_JS: &str = "
const box = document.querySelector(arguments[0]);
if (!box) return null;
const seen = (cue) => Number(getComputedStyle(box.querySelector(':scope > .cue.' + cue), '::after').opacity);
const edge = box.getBoundingClientRect();
const top = box.querySelector(':scope > .cue.top').getBoundingClientRect();
const bottom = box.querySelector(':scope > .cue.bottom').getBoundingClientRect();
return { shown: [seen('top'), seen('bottom')],
  off: [Math.round(top.top - edge.top), Math.round(edge.bottom - bottom.bottom)] };";

/// Waits until the cues of the box named show at its ends as `shown` tells, and asserts that
/// those shown lie at the box's own edges.
async fn cues_shown(page: &Page, selector: &str, shown: [u8; 2], what: &str) {
    let at = page
        .until(
            what,
            &format!(
                "const at = (() => {{ {CUES_JS} }})(); \
                 return at && at.shown[0] === {} && at.shown[1] === {} ? at : null;",
                shown[0], shown[1]
            ),
            json!([selector]),
        )
        .await;
    // within the padding that keeps the ring of the keys whole
    let off = numbers(&at["off"]);
    assert!(
        off.iter()
            .zip(shown)
            .all(|(one, cue)| cue == 0 || one.abs() <= 5.0),
        "{what}: the cues shown are not at the edges of what scrolls: {at}"
    );
}

async fn cues_while_more(page: Arc<Page>, server: Arc<Server>) {
    let told = page.before_each_page(EDITING_JS).await;
    // a window high enough for all the fields, then one too low for them
    page.look("light", 1280, 1024).await;
    page.open(&server.url("/edit")).await;
    let fill = "form.edit-form [data-fill]";
    page.until(
        "the edit's form",
        "return !!document.querySelector('form.edit-form details.also');",
        Value::Null,
    )
    .await;
    cues_shown(&page, fill, [0, 0], "all the fields seen: no cue").await;
    page.look("light", 1280, 720).await;
    cues_shown(
        &page,
        fill,
        [0, 1],
        "a low window, fields below: the cue at the bottom",
    )
    .await;
    // one picture in, its instruction written
    page.js(
        "const said = document.getElementById('positive'); \
         said.value = 'make the sky orange'; \
         said.dispatchEvent(new Event('input', { bubbles: true })); \
         document.querySelector('[data-region=finals] [data-cell][data-state=done]').focus();",
        Value::Null,
    )
    .await;
    page.keys(&["a"]).await;
    page.until(
        "one picture is in",
        "return document.querySelectorAll('form.edit-form .inputs ol.chips > li').length === 1 \
             && !document.getElementById('edit-why');",
        Value::Null,
    )
    .await;
    page.js(
        "const also = document.querySelector('form.edit-form details.also'); \
         also.open = true; also.querySelector('input[type=checkbox]').click(); \
         document.querySelector('[data-region=finals] [data-cell][data-state=done]').focus();",
        Value::Null,
    )
    .await;
    page.keys(&["a"]).await;
    cues_shown(
        &page,
        fill,
        [0, 1],
        "more fields below: the cue at the bottom",
    )
    .await;
    page.js(
        "const fill = document.querySelector('form.edit-form [data-fill]'); \
         fill.scrollTop = (fill.scrollHeight - fill.clientHeight) / 2;",
        Value::Null,
    )
    .await;
    cues_shown(&page, fill, [1, 1], "fields above and below: both cues").await;
    page.js(
        "document.querySelector('form.edit-form [data-fill]').scrollTop = 1e6;",
        Value::Null,
    )
    .await;
    cues_shown(
        &page,
        fill,
        [1, 0],
        "scrolled to the end: the cue at the top",
    )
    .await;

    // a template's dialog, low and tall
    let body = "[role=dialog] .modal-body";
    page.open(&server.url("/templates")).await;
    click(&page, "button", "新しい型").await;
    cues_shown(&page, body, [0, 1], "a template's dialog in a low window").await;
    page.look("light", 1280, 1000).await;
    cues_shown(&page, body, [0, 0], "a template's dialog in a tall window").await;
    page.forget(told).await;
}

/// Asserts that no field told of by `COVERED_JS` lies under anything, and that what sends the
/// edit is in a window of 1280 by 720.
fn check_clear(at: &Value, width: u32, state: &str) {
    assert!(
        at["wrong"].as_array().is_some_and(Vec::is_empty),
        "at {width}, {state}: a field of the edit lies under something: {at}"
    );
    let send = numbers(&at["send"]);
    assert!(
        width < 1024 || (send[0] >= 0.0 && send[1] <= send[2]),
        "at {width}, {state}: what sends the edit is out of the window: {at}"
    );
}

async fn seen_in_low_and_narrow_windows(page: Arc<Page>, server: Arc<Server>) {
    let told = page.before_each_page(EDITING_JS).await;
    page.look("light", 1280, 720).await;
    page.open(&server.url("/edit")).await;
    // a template kept from the edit, once a model to edit with is there, and one made on its
    // own screen
    page.until(
        "the edit can be kept as a template",
        "const keep = document.querySelector('form.edit-form [data-keep-template]'); \
         if (!keep || keep.disabled) return false; \
         keep.click(); \
         return true;",
        Value::Null,
    )
    .await;
    let at = page
        .until(
            "the template's dialog",
            SEEN_JS,
            json!(["[role=dialog] button", ["保存", "キャンセル"]]),
        )
        .await;
    assert_seen(&at, "what keeps the template from the edit");
    page.open(&server.url("/templates")).await;
    click(&page, "button", "新しい型").await;
    let at = page
        .until(
            "the dialog of a new template",
            SEEN_JS,
            json!(["[role=dialog] button", ["保存", "キャンセル"]]),
        )
        .await;
    assert_seen(&at, "what keeps a new template");
    page.forget(told).await;

    // the choices of the bar of the pictures chosen, at the foot of a narrow window
    page.look("light", 375, 812).await;
    page.open(&server.url("/shelf")).await;
    click(&page, ".shelf-screen button", "選ぶ").await;
    page.until(
        "a picture is chosen",
        "const cell = document.querySelector('.shelf-screen [data-cell][data-state=done]'); \
         cell?.click(); \
         return cell !== null;",
        Value::Null,
    )
    .await;
    click(&page, ".shelf-screen [role=group] button", "使う").await;
    page.until(
        "the choices of the bar",
        "return document.getElementById('chosen-choices') !== null;",
        Value::Null,
    )
    .await;
    let at = page
        .settled(
            "const list = document.getElementById('chosen-choices'); \
             if (!list) return null; \
             const box = list.getBoundingClientRect(); \
             const band = document.querySelector('[data-band]').getBoundingClientRect(); \
             return [box.top, box.bottom, band.bottom, innerHeight, \
               list.scrollHeight > list.clientHeight ? 1 : 0];",
            Value::Null,
        )
        .await;
    let at = numbers(&at);
    assert!(
        at[0] >= at[2] && at[1] <= at[3],
        "the choices of the bar are out of the window: {at:?}"
    );
}

/// Where the surface the mask is painted on lies in the window, and the picture's size.
const SURFACE_JS: &str = "
const surface = document.querySelector('canvas[aria-label=塗る面]');
if (!surface) return null;
const box = surface.getBoundingClientRect();
if (box.width === 0) return null;
return { box: [box.left, box.top, box.width, box.height], size: [surface.width, surface.height],
  touch: getComputedStyle(surface).touchAction };";

/// Whether the surface is painted at points along the line from `from` to `to`, in the
/// window, read off its canvas.
const PAINTED_JS: &str = "
const [from, to, steps] = arguments;
const surface = document.querySelector('canvas[aria-label=塗る面]');
const box = surface.getBoundingClientRect();
const context = surface.getContext('2d');
const painted = [];
for (let step = 0; step <= steps; step += 1) {
  const x = from[0] + (to[0] - from[0]) * step / steps;
  const y = from[1] + (to[1] - from[1]) * step / steps;
  const px = Math.floor((x - box.left) * surface.width / box.width);
  const py = Math.floor((y - box.top) * surface.height / box.height);
  painted.push(context.getImageData(px, py, 1, 1).data[3] > 0);
}
return painted;";

/// The mask the page asks with, read once it is: its size, and its value on the line painted
/// and away from it.
const MASK_JS: &str = "
if (!window.asked) return null;
if (window.maskRead) return window.maskRead;
if (!window.maskReading) {
  window.maskReading = true;
  const image = new Image();
  image.onload = () => {
    const canvas = document.createElement('canvas');
    canvas.width = image.width;
    canvas.height = image.height;
    const context = canvas.getContext('2d');
    context.drawImage(image, 0, 0);
    const at = (x, y) => context.getImageData(Math.floor(x * image.width),
      Math.floor(y * image.height), 1, 1).data[0];
    window.maskRead = { size: [image.width, image.height], on: at(0.5, 0.3), off: at(0.5, 0.8) };
  };
  image.src = window.asked.mask;
}
return null;";

async fn mask_painted(page: Arc<Page>, server: Arc<Server>) {
    // the desk of the tests has no model of SDXL: the page is told one can be drawn with
    let told = page
        .before_each_page(
            "const sent = window.fetch; \
             window.fetch = async (input, init) => { \
               const answer = await sent(input, init); \
               if (!String(input).includes('/api/models')) return answer; \
               const told = await answer.json(); \
               told.models = told.models.map((model) => model.family === 'sdxl' \
                 ? {...model, available: true, missing: []} : model); \
               return new Response(JSON.stringify(told), \
                 {status: 200, headers: {'content-type': 'application/json'}}); \
             };",
        )
        .await;
    page.look("light", 1280, 720).await;
    open_shelf(&page, &server).await;
    page.js(
        "document.querySelector('[data-region=finals] [data-cell][data-state=done]').click();",
        Value::Null,
    )
    .await;
    draw_again(&page).await;
    let at = page
        .until("the surface is laid out", SURFACE_JS, Value::Null)
        .await;
    assert_eq!(at["touch"], "none", "a touch scrolls the page: {at}");
    let place = numbers(&at["box"]);
    let (left, top, wide, high) = (place[0], place[1], place[2], place[3]);
    let from = ((left + wide * 0.2).round(), (top + high * 0.3).round());
    let to = ((left + wide * 0.8).round(), (top + high * 0.3).round());
    // pressed, moved across at once, let go: no event between the ends
    page.pointer(&[
        json!({"type": "pointerMove", "x": from.0, "y": from.1}),
        json!({"type": "pointerDown", "button": 0}),
        json!({"type": "pointerMove", "x": to.0, "y": to.1, "duration": 0}),
        json!({"type": "pointerUp", "button": 0}),
    ])
    .await;
    let painted = page
        .js(PAINTED_JS, json!([[from.0, from.1], [to.0, to.1], 40]))
        .await;
    assert!(
        painted
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one == &json!(true)),
        "the line is broken: {painted}"
    );

    // the mask asked with, taken before it is sent
    page.js(
        "window.asked = null; const sent = window.fetch; \
         window.fetch = (url, init) => { \
           if (String(url).includes('/api/inpaints')) { \
             window.asked = JSON.parse(init.body); \
             return Promise.resolve(new Response( \
               JSON.stringify({id: 1, created: 0, recipe: null, finals: []}), \
               {status: 201, headers: {'content-type': 'application/json'}})); \
           } \
           return sent(url, init); \
         }; \
         const field = document.querySelector('#inpaint-prompt'); field.value = 'a blue bucket'; \
         field.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertFromPaste'}));",
        Value::Null,
    )
    .await;
    // the button waits for what is drawn there
    page.until(
        "the button can ask",
        "const ask = [...document.querySelectorAll('button')] \
           .find((one) => one.textContent.trim() === '描き直す'); \
         if (!ask || ask.disabled) return false; ask.click(); return true;",
        Value::Null,
    )
    .await;
    let mask = page
        .until("the mask is asked with", MASK_JS, Value::Null)
        .await;
    assert_eq!(
        mask["size"], at["size"],
        "the mask is not of the picture's size: {mask} {at}"
    );
    assert_eq!(mask["on"], 255, "the line is not white in the mask: {mask}");
    assert_eq!(mask["off"], 0, "the mask paints past the line: {mask}");
    page.forget(told).await;
}

/// Opens the drawing again of the picture of the viewer, by the choices of its button.
async fn draw_again(page: &Page) {
    page.until(
        "the viewer opens",
        "return document.querySelector('[role=dialog] [data-menu]') !== null;",
        Value::Null,
    )
    .await;
    page.js(
        "document.querySelector('[role=dialog] [data-menu]').click();",
        Value::Null,
    )
    .await;
    page.until(
        "the choices open",
        "const one = document.querySelector('[data-inpaint]'); \
         if (!one) return false; one.click(); return true;",
        Value::Null,
    )
    .await;
}

/// Where the dialog of drawing again, its picture and the button that asks lie.
const INPAINT_JS: &str = "
const dialog = document.querySelector('[role=dialog]');
const surface = dialog?.querySelector('canvas[aria-label=塗る面]');
const ask = [...(dialog?.querySelectorAll('button') ?? [])].find((one) => one.textContent.trim() === '描き直す');
if (!surface || !ask || surface.getBoundingClientRect().width === 0) return null;
const box = (element) => { const at = element.getBoundingClientRect(); return [at.left, at.top, at.right, at.bottom]; };
return { dialog: box(dialog), surface: box(surface), ask: box(ask),
  scrolls: dialog.scrollHeight - dialog.clientHeight,
  pageWidth: document.documentElement.scrollWidth };";

async fn inpaint_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height, least) in [(375, 812, 200.0), (768, 1024, 400.0), (1280, 720, 380.0)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open_shelf(&page, &server).await;
        page.js(
            "document.querySelector('[data-region=finals] [data-cell][data-state=done]').click();",
            Value::Null,
        )
        .await;
        draw_again(&page).await;
        let at = page
            .until("the dialog is laid out", INPAINT_JS, Value::Null)
            .await;
        let dialog = numbers(&at["dialog"]);
        let surface = numbers(&at["surface"]);
        let ask = numbers(&at["ask"]);
        assert_eq!(at["scrolls"], 0, "{look}: the dialog scrolls: {at}");
        assert!(
            surface[1] >= dialog[1] && surface[3] <= dialog[3] + 0.5,
            "{look}: the picture is not whole in the dialog: {at}"
        );
        assert!(
            ask[3] <= dialog[3] + 0.5 && ask[3] <= f64::from(height),
            "{look}: the button that asks is out of view: {at}"
        );
        assert!(
            (surface[2] - surface[0]).max(surface[3] - surface[1]) >= least,
            "{look}: the picture is shown smaller than {least}px: {at}"
        );
        assert_eq!(at["pageWidth"], width, "{look}: {at}");
        page.keys(&[ESCAPE]).await;
    }
}

/// Where the words by their categories lie in the window and where the form ends, whether the
/// pictures are shown, and their words: how many columns they stand in and how wide the
/// narrowest is.
const WORDS_JS: &str = "
const panel = document.querySelector('.tag-browser');
const words = [...(panel?.querySelectorAll('.words li') ?? [])]
  .map((word) => word.getBoundingClientRect());
if (words.length === 0) return null;
const at = panel.getBoundingClientRect();
return {
  panel: [at.left, at.right, at.top, at.bottom],
  formEnd: document.querySelector('aside.side').getBoundingClientRect().right,
  pictures: document.querySelector('.pictures').getClientRects().length > 0,
  columns: new Set(words.map((word) => Math.round(word.left))).size,
  narrowest: Math.min(...words.map((word) => word.width)),
  pageWidth: document.documentElement.scrollWidth,
};";

async fn words_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    // (window, the columns its words stand in)
    for (width, height, columns) in [(1440, 900, 2), (1280, 720, 2), (1024, 768, 1)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open(&page, &server).await;
        // opened with the keys on a candidate
        page.js(
            "document.querySelectorAll('[data-region=candidates] [data-cell]')[2].focus();",
            Value::Null,
        )
        .await;
        page.chord(&[CONTROL, "/"]).await;
        page.until(
            "the words open with those of the place shown",
            WORDS_JS,
            Value::Null,
        )
        .await;
        let at = page.settled(WORDS_JS, Value::Null).await;
        assert_eq!(at["pageWidth"], width, "{look}: the page widens: {at}");
        assert_eq!(
            at["pictures"], false,
            "{look}: the pictures are shown with the words: {at}"
        );
        // all that is right of the form, from the bar to the foot of the window
        let end = RAIL_WIDE + FORM_WIDE;
        assert!(
            near(at["formEnd"].as_f64().unwrap(), end),
            "{look}: the form is not beside the words: {at}"
        );
        let panel = numbers(&at["panel"]);
        assert!(
            near(panel[0], end)
                && near(panel[1], f64::from(width))
                && near(panel[2], BAR_HIGH)
                && near(panel[3], f64::from(height)),
            "{look}: the words do not take all that is right of the form: {at}"
        );
        assert_eq!(
            at["columns"], columns,
            "{look}: the words do not stand in the columns that fit: {at}"
        );
        assert!(
            at["narrowest"].as_f64().unwrap() >= 260.0,
            "{look}: a word is squeezed narrower than 260px: {at}"
        );
        // closed, the pictures are back with the keys where they were
        page.keys(&[ESCAPE]).await;
        page.until(
            "the pictures are back with the keys on the candidate",
            "const cells = [...document.querySelectorAll('[data-region=candidates] [data-cell]')]; \
             return document.querySelector('.tag-browser') === null \
                && document.querySelector('.pictures').getClientRects().length > 0 \
                && cells.indexOf(document.activeElement) === 2;",
            Value::Null,
        )
        .await;
    }

    words_in_a_narrow_window(&page, &server).await;
}

/// The words by their categories as a sheet at the bottom of a narrow window: the menu opens
/// over it; the end of the page, and a cell the keys are on, come above it.
async fn words_in_a_narrow_window(page: &Page, server: &Server) {
    page.look("light", 375, 812).await;
    open(page, server).await;
    page.js("document.activeElement?.blur();", Value::Null)
        .await;
    page.chord(&[CONTROL, "/"]).await;
    page.until(
        "the panel opens",
        "return document.querySelector('.tag-browser [data-place][tabindex=\"0\"]') !== null;",
        Value::Null,
    )
    .await;
    let end = page
        .js(
            "scrollTo(0, document.documentElement.scrollHeight); \
             const cells = [...document.querySelectorAll('main [data-cell]')]; \
             const last = cells[cells.length - 1].getBoundingClientRect(); \
             const sheet = document.querySelector('.tag-browser').getBoundingClientRect(); \
             return [last.bottom, sheet.top, document.documentElement.scrollWidth];",
            Value::Null,
        )
        .await;
    let end = numbers(&end);
    assert!(
        end[0] <= end[1],
        "the end of the page stays under the panel: {end:?}"
    );
    assert!(near(end[2], 375.0), "the panel widens the page: {end:?}");
    let kept = page
        .js(
            "scrollTo(0, 0); const cell = document.querySelector('main [data-cell]'); cell.focus(); \
             const box = cell.getBoundingClientRect(); \
             const sheet = document.querySelector('.tag-browser').getBoundingClientRect(); \
             return [box.bottom, sheet.top];",
            Value::Null,
        )
        .await;
    let kept = numbers(&kept);
    assert!(
        kept[0] <= kept[1] + 0.5,
        "a cell the keys are on is under the panel: {kept:?}"
    );
    page.js(
        "document.querySelector('[aria-controls=menu]').click();",
        Value::Null,
    )
    .await;
    page.until(
        "the menu opens",
        "const menu = document.querySelector('nav.menu'); \
         return menu !== null && menu.getAnimations().every((a) => a.playState !== 'running');",
        Value::Null,
    )
    .await;
    let menu = page.settled(MENU_JS, Value::Null).await;
    let last = page
        .js(
            "const rows = document.querySelectorAll('nav.menu a, nav.menu button'); \
             const row = rows[rows.length - 1]; \
             const box = row.getBoundingClientRect(); \
             return row.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));",
            Value::Null,
        )
        .await;
    assert_eq!(
        (&menu["over"], &last),
        (&json!(true), &json!(true)),
        "the menu is under the panel: {menu}"
    );
    page.keys(&[ESCAPE]).await;
}

/// The prompts of the entries the history lists, once it shows them.
const HISTORY_JS: &str = "
const dialog = document.querySelector('[role=dialog][aria-label=プロンプト履歴]');
const prompts = [...(dialog?.querySelectorAll('[role=option] .prompt') ?? [])]
  .map((prompt) => prompt.textContent);
return prompts.length > 0 && document.activeElement?.id === 'history-search' ? prompts : null;";

async fn history_by_ctrl_r(page: Arc<Page>, server: Arc<Server>) {
    open(&page, &server).await;
    // a mark of this load of the page, which a reload takes away; and whether the browser's
    // own Ctrl+R (the reload, which the headless shell does not act on) was called off
    page.js(
        "window.stayed = true; window.reloads = []; document.activeElement?.blur(); \
         window.addEventListener('keydown', (event) => { \
           if (event.ctrlKey && event.key === 'r') { \
             setTimeout(() => window.reloads.push(!event.defaultPrevented)); \
           } \
         }, true);",
        Value::Null,
    )
    .await;
    page.chord(&[CONTROL, "r"]).await;
    let listed = page
        .until("the history opens from the page", HISTORY_JS, Value::Null)
        .await;
    let first = listed[0].as_str().unwrap().to_owned();
    page.keys(&[ESCAPE]).await;
    page.until(
        "the history closes",
        "return document.querySelector('[aria-label=プロンプト履歴]') === null;",
        Value::Null,
    )
    .await;

    // from the prompt, with something written in it
    page.js("document.querySelector('#positive').focus();", Value::Null)
        .await;
    page.keys(&["w", "a", "v", "e", "s"]).await;
    page.chord(&[CONTROL, "r"]).await;
    page.until("the history opens from a field", HISTORY_JS, Value::Null)
        .await;
    let stayed = page
        .js(
            "return [window.stayed === true, window.reloads];",
            Value::Null,
        )
        .await;
    assert_eq!(
        stayed,
        json!([true, [false, false]]),
        "Ctrl+R loads the page again"
    );
    page.keys(&[ENTER]).await;
    let back = page
        .until(
            "the prompt comes back",
            "const field = document.querySelector('#positive'); \
             return document.activeElement === field && field.value !== 'waves' ? field.value : null;",
            Value::Null,
        )
        .await;
    assert_eq!(back, first.as_str(), "the first entry is not brought back");
    page.chord(&[CONTROL, "z"]).await;
    let undone = page
        .js(
            "return document.querySelector('#positive').value;",
            Value::Null,
        )
        .await;
    assert_eq!(undone, "waves", "Ctrl+Z does not take the prompt back");
}

/// Where the draw button is in the page, what the text sent holds and for which family, and
/// where the foot of the form lies against the window.
const PLACES_JS: &str = "
const sent = document.querySelector('details[aria-label=送る文]');
const draw = document.querySelector('form.gacha-form button[type=submit]').getBoundingClientRect();
return {
  draw: draw.top + scrollY,
  foot: innerHeight - document.querySelector('form.gacha-form .send').getBoundingClientRect().bottom,
  line: sent.querySelector('[data-prompt=positive]')?.textContent.trim() ?? '',
  family: sent.dataset.family ?? null,
  folded: !sent.open,
};";

async fn draw_button_in_its_place(page: Arc<Page>, server: Arc<Server>) {
    let long = "a lighthouse on a cliff, waves, sunset, cloud, seashell, sea foam, a quiet \
        harbour at dusk, gulls over the water, (sea breeze:1.2), a small boat, lamps along the \
        pier, a long shadow on the sand";
    for (width, height) in [(1280, 720), (375, 812)] {
        let look = format!("{width}x{height}");
        let wide = width >= 1024;
        page.look("light", width, height).await;
        open(&page, &server).await;
        let empty = page.js(PLACES_JS, Value::Null).await;
        assert_eq!(
            (&empty["line"], &empty["folded"]),
            (&json!(""), &json!(true)),
            "{look}: the text sent is not folded away, empty, before writing: {empty}"
        );
        if wide {
            assert!(
                near(empty["foot"].as_f64().unwrap(), 0.0),
                "{look}: the draw button is not at the foot of the window: {empty}"
            );
        }
        let unmoved = |now: &Value, with: &str| {
            assert!(
                (empty["draw"].as_f64().unwrap() - now["draw"].as_f64().unwrap()).abs() < 0.5,
                "{look}: the draw button moves with {with}: {empty} {now}"
            );
        };
        // written as a paste would, which opens no list
        page.js(
            "const field = document.querySelector('#positive'); field.focus(); \
             field.value = arguments[0]; \
             field.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertFromPaste'}));",
            json!([long]),
        )
        .await;
        let written = page
            .until(
                "the text sent is told",
                &format!("const now = (() => {{ {PLACES_JS} }})(); return now.line.startsWith('a lighthouse') ? now : null;"),
                Value::Null,
            )
            .await;
        unmoved(&written, "what is written");
        // another model
        page.js(
            "const select = document.querySelector('select'); \
             select.value = 'anima-aesthetic-v1.1'; \
             select.dispatchEvent(new Event('change', {bubbles: true}));",
            Value::Null,
        )
        .await;
        let other = page
            .until(
                "the text sent for the other model is told",
                &format!(
                    "const now = (() => {{ {PLACES_JS} }})(); \
                     return document.querySelector('select').value === 'anima-aesthetic-v1.1' \
                        && now.line !== '' ? now : null;"
                ),
                Value::Null,
            )
            .await;
        unmoved(&other, "the model");
        if wide {
            // unfolded, what is sent and the negative scroll within the form
            page.js(
                "document.querySelectorAll('form.gacha-form details.fold').forEach((fold) => (fold.open = true));",
                Value::Null,
            )
            .await;
            let unfolded = page.settled(PLACES_JS, Value::Null).await;
            assert_eq!(unfolded["folded"], false, "{look}: {unfolded}");
            unmoved(&unfolded, "what is unfolded");
        }
        page.js(
            "const field = document.querySelector('#positive'); field.value = ''; \
             field.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'deleteByCut'}));",
            Value::Null,
        )
        .await;
    }
}

async fn drawn_in_a_narrow_window(page: Arc<Page>, server: Arc<Server>) {
    page.look("light", 375, 812).await;
    open(&page, &server).await;
    page.js("document.querySelector('#positive').focus();", Value::Null)
        .await;
    page.keys(&["a", " ", "c", "a", "t"]).await;
    page.chord(&[CONTROL, ENTER]).await;
    page.until(
        "the gacha drawn is brought into view below the band",
        "const gachas = document.querySelectorAll('[data-gacha]'); \
         if (gachas.length !== 3) return false; \
         const at = gachas[0].getBoundingClientRect(); \
         const band = document.querySelector('[data-band]').getBoundingClientRect(); \
         return at.top >= band.bottom && at.top < innerHeight / 2 \
             && document.activeElement === gachas[0].querySelector('[data-cell]');",
        Value::Null,
    )
    .await;
    // what it asked for is called off and removed again so later tests see the initial gachas
    let gachas = until(&server, "/api/gachas", |_| true).await;
    let id = &gachas["gachas"][0]["id"];
    let http = reqwest::Client::new();
    http.post(server.url(&format!("/api/gachas/{id}/cancel")))
        .send()
        .await
        .unwrap();
    http.delete(server.url(&format!("/api/gachas/{id}")))
        .send()
        .await
        .unwrap();
}

async fn assert_prompt_tools_layout(page: &Page, width: u32, look: &str) {
    // Write a prompt referencing the LoRA so the LoRA badge renders as `LoRA (1)`.
    page.js(
        "const field = document.querySelector('#positive'); \
         field.value = '<lora:style_a:0.8>, blue sky'; \
         field.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertFromPaste'}));",
        Value::Null,
    )
    .await;
    let tools_at = page
        .until(
            "PromptTools renders llm buttons and LoRA badge",
            "const btn = document.querySelector('.gacha-form [data-loras-open]'); \
             const card = document.querySelector('#positive')?.closest('.card'); \
             const row = card?.querySelector('.label-row'); \
             if (!btn || !btn.textContent.includes('(1)') || !row) return null; \
             const cardBox = card.getBoundingClientRect(); \
             const overflowed = [...row.querySelectorAll('button')].some((b) => { \
               const r = b.getBoundingClientRect(); \
               return r.left < cardBox.left - 0.5 || r.right > cardBox.right + 0.5; \
             }); \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               overflowed, \
               buttons: [...row.querySelectorAll('button')].map((b) => b.textContent.trim() || b.getAttribute('aria-label')), \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        tools_at["pageWidth"], width,
        "{look}: PromptTools with llm + LoRA badge widens the page: {tools_at}"
    );
    assert_eq!(
        tools_at["overflowed"], false,
        "{look}: PromptTools buttons overflow the prompt card: {tools_at}"
    );
}

async fn assert_picker_modal(
    page: &Page,
    width: u32,
    look: &str,
    trigger: &str,
    dialog_label: &str,
    search_id: &str,
) {
    page.js(
        "const btn = document.querySelector(arguments[0]); btn.focus(); btn.click();",
        json!(trigger),
    )
    .await;
    let modal_at = page
        .until(
            &format!("{dialog_label} opens with autofocus on {search_id}"),
            "const {label, search} = arguments[0]; \
             const dialog = document.querySelector(`[role=dialog][aria-label=\"${label}\"]`); \
             const input = document.getElementById(search); \
             if (!dialog || document.activeElement !== input) return null; \
             const box = dialog.getBoundingClientRect(); \
             const scrim = dialog.previousElementSibling; \
             const closeBtn = dialog.querySelector('.modal-head button[aria-label=\"閉じる\"]'); \
             const closeBox = closeBtn.getBoundingClientRect(); \
             const cx = Math.round(box.left + box.width / 2); \
             const cy = Math.round(box.top + box.height / 2); \
             const closeX = Math.round(closeBox.left + closeBox.width / 2); \
             const closeY = Math.round(closeBox.top + closeBox.height / 2); \
             const pics = document.querySelector('#pictures'); \
             const picsBox = pics ? pics.getBoundingClientRect() : null; \
             const overlapLeft = picsBox ? Math.max(box.left + 4, picsBox.left + 4) : cx; \
             const overlapRight = picsBox ? Math.min(box.right - 4, picsBox.right - 4) : cx; \
             const overlapX = overlapRight > overlapLeft ? Math.round((overlapLeft + overlapRight) / 2) : cx; \
             const scrimX = Math.min(innerWidth - 4, Math.round(box.right + 12)); \
             const hitCenter = document.elementFromPoint(cx, cy); \
             const hitOverlap = document.elementFromPoint(overlapX, cy); \
             const hitClose = document.elementFromPoint(closeX, closeY); \
             const hitScrim = scrimX < innerWidth && box.right + 8 < innerWidth \
               ? document.elementFromPoint(scrimX, cy) === scrim \
               : true; \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               inside: box.left >= 15.5 && box.right <= innerWidth - 15.5 && box.top >= 0 && box.bottom <= innerHeight, \
               portaled: dialog.parentElement === document.body && dialog.closest('.side') === null && scrim?.parentElement === document.body, \
               hasPastGachas: document.querySelectorAll('#pictures [data-gacha]').length > 0, \
               hitCenter: dialog.contains(hitCenter), \
               hitOverlap: dialog.contains(hitOverlap), \
               hitClose: dialog.contains(hitClose), \
               hitScrim, \
             };",
            json!({"label": dialog_label, "search": search_id}),
        )
        .await;
    assert_eq!(
        modal_at["pageWidth"], width,
        "{look}: {dialog_label} widens the page: {modal_at}"
    );
    assert_eq!(
        modal_at["inside"], true,
        "{look}: {dialog_label} leaves the viewport: {modal_at}"
    );
    assert_eq!(
        modal_at["portaled"], true,
        "{look}: {dialog_label} is not portaled directly under document.body outside .side: {modal_at}"
    );
    assert_eq!(
        modal_at["hasPastGachas"], true,
        "{look}: expected past gachas in #pictures while testing {dialog_label}: {modal_at}"
    );
    assert_eq!(
        modal_at["hitCenter"], true,
        "{look}: {dialog_label} center is occluded behind another stacking context: {modal_at}"
    );
    assert_eq!(
        modal_at["hitOverlap"], true,
        "{look}: {dialog_label} over #pictures is occluded: {modal_at}"
    );
    assert_eq!(
        modal_at["hitClose"], true,
        "{look}: {dialog_label} close button is occluded: {modal_at}"
    );
    assert_eq!(
        modal_at["hitScrim"], true,
        "{look}: {dialog_label} scrim over #pictures is occluded: {modal_at}"
    );
    page.keys(&[ESCAPE]).await;
    page.until(
        &format!("{dialog_label} closes and restores focus to trigger"),
        "return document.querySelector('[role=dialog]') === null \
            && document.activeElement === document.querySelector(arguments[0]);",
        json!(trigger),
    )
    .await;
}

/// Verifies that in a wide layout with past gachas rendered in `#pictures`, a modal opened from
/// the sticky left column (`aside.side`) accepts real pointer clicks over `#pictures` without
/// clicking through to past gachas behind it.
async fn assert_wide_modal_pointer_clickable(page: &Page, look: &str) {
    page.js(
        "const btn = document.querySelector('.gacha-form [data-loras-open]'); btn.focus(); btn.click();",
        Value::Null,
    )
    .await;
    let action_spot = page
        .until(
            "LoRA picker action button lies over #pictures and is hit-testable",
            "const dialog = document.querySelector('[role=dialog][aria-label=\"LoRA を選ぶ\"]'); \
             const btn = dialog?.querySelector('[data-picker-lora=\"style_a\"] button'); \
             const pics = document.querySelector('#pictures'); \
             if (!dialog || !btn || !pics) return null; \
             const b = btn.getBoundingClientRect(); \
             const p = pics.getBoundingClientRect(); \
             const x = Math.round(b.left + b.width / 2); \
             const y = Math.round(b.top + b.height / 2); \
             const hit = document.elementFromPoint(x, y); \
             return { \
               x, y, \
               overPictures: x >= p.left && x <= p.right && y >= p.top && y <= p.bottom, \
               hitButton: hit === btn || btn.contains(hit), \
               label: btn.textContent.trim(), \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        action_spot["overPictures"], true,
        "{look}: expected LoRA row action button to overlap #pictures: {action_spot}"
    );
    assert_eq!(
        action_spot["hitButton"], true,
        "{look}: LoRA row action button over #pictures is occluded: {action_spot}"
    );
    assert_eq!(
        action_spot["label"], "解除",
        "{look}: expected applied LoRA button to show 解除: {action_spot}"
    );

    // Real pointer click on the LoRA action button over #pictures toggles the LoRA.
    page.pointer(&[
        json!({"type": "pointerMove", "x": action_spot["x"], "y": action_spot["y"]}),
        json!({"type": "pointerDown", "button": 0}),
        json!({"type": "pointerUp", "button": 0}),
    ])
    .await;
    let toggled = page
        .until(
            "real pointer click removes style_a LoRA and keeps only LoRA picker open",
            "const dialog = document.querySelector('[role=dialog][aria-label=\"LoRA を選ぶ\"]'); \
             const btn = dialog?.querySelector('[data-picker-lora=\"style_a\"] button'); \
             const prompt = document.querySelector('#positive')?.value ?? ''; \
             if (!btn || btn.textContent.trim() !== '追加') return null; \
             return { \
               dialogs: document.querySelectorAll('[aria-modal=\"true\"]').length, \
               removedFromPrompt: !prompt.includes('<lora:style_a:'), \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        toggled["dialogs"], 1,
        "{look}: clicking over #pictures opened another dialog behind LoRA picker: {toggled}"
    );
    assert_eq!(
        toggled["removedFromPrompt"], true,
        "{look}: real pointer click did not remove style_a from prompt: {toggled}"
    );

    // Real pointer click on the modal close button (also over #pictures) closes the modal.
    let close_spot = page
        .js(
            "const btn = document.querySelector('[role=dialog][aria-label=\"LoRA を選ぶ\"] .modal-head button[aria-label=\"閉じる\"]'); \
             const b = btn.getBoundingClientRect(); \
             return [Math.round(b.left + b.width / 2), Math.round(b.top + b.height / 2)];",
            Value::Null,
        )
        .await;
    page.pointer(&[
        json!({"type": "pointerMove", "x": close_spot[0], "y": close_spot[1]}),
        json!({"type": "pointerDown", "button": 0}),
        json!({"type": "pointerUp", "button": 0}),
    ])
    .await;
    page.until(
        "real pointer click on close button closes LoRA picker and restores focus",
        "return document.querySelector('[role=dialog]') === null \
            && document.activeElement === document.querySelector('.gacha-form [data-loras-open]');",
        Value::Null,
    )
    .await;
}

async fn prompt_tools_and_pickers_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    // Enable llm: true and provide an installed Anima LoRA so PromptTools shows every control
    // (presets, LoRA badge, LLM convert buttons, and icon buttons) at once.
    let hook = page
        .before_each_page(
            "(() => { \
               const sent = window.fetch; \
               window.fetch = async (input, init) => { \
                 const url = String(input); \
                 const answer = await sent(input, init); \
                 if (url.endsWith('/api/info')) { \
                   const info = await answer.json(); \
                   info.llm = true; \
                   return new Response(JSON.stringify(info), \
                     {status: 200, headers: {'content-type': 'application/json'}}); \
                 } \
                 if (url.endsWith('/api/loras')) { \
                   return new Response(JSON.stringify({ \
                     installs: true, \
                     loras: [{ \
                       id: 1, name: 'style_a', title: 'Style A', family: 'anima', \
                       strength: 0.8, trained_words: ['watercolor'], state: 'ready', \
                       error: null, progress: null, preview: null, \
                       insert: '<lora:style_a:0.8>, watercolor' \
                     }] \
                   }), {status: 200, headers: {'content-type': 'application/json'}}); \
                 } \
                 return answer; \
               }; \
             })();",
        )
        .await;

    for (width, height, theme) in [
        (1280, 720, "dark"),
        (1280, 720, "light"),
        (375, 812, "dark"),
        (320, 640, "light"),
    ] {
        let look = format!("{width}x{height} {theme}");
        page.look(theme, width, height).await;
        open(&page, &server).await;
        assert_prompt_tools_layout(&page, width, &look).await;
        assert_picker_modal(
            &page,
            width,
            &look,
            ".gacha-form [data-presets]",
            "プリセット",
            "preset-search",
        )
        .await;
        assert_picker_modal(
            &page,
            width,
            &look,
            ".gacha-form [data-loras-open]",
            "LoRA を選ぶ",
            "lora-search",
        )
        .await;
        if width >= 1024 {
            assert_wide_modal_pointer_clickable(&page, &look).await;
        }
    }

    page.forget(hook).await;
}

async fn assert_controlnet_and_guided_range(page: &Page, width: u32, look: &str) {
    // Switch model to SDXL, unfold ControlNetPanel, and add a slot.
    page.js(
        "const select = document.querySelector('form.gacha-form select'); \
         select.value = 'sample-sdxl'; \
         select.dispatchEvent(new Event('change', {bubbles: true}));",
        Value::Null,
    )
    .await;
    page.until(
        "ControlNet fold appears for SDXL",
        "const fold = document.querySelector('details[data-fold=controlnet]'); \
         if (!fold) return false; \
         fold.open = true; \
         const add = fold.querySelector('.cn-add'); \
         if (!add) return false; \
         add.click(); \
         return true;",
        Value::Null,
    )
    .await;
    let cn_at = page
        .until(
            "ControlNet slot and GuidedRange render within card",
            "const slot = document.querySelector('[data-cn-slot=\"0\"]'); \
             const card = slot?.closest('.card'); \
             if (!slot || !card) return null; \
             const cardBox = card.getBoundingClientRect(); \
             const slotBox = slot.getBoundingClientRect(); \
             const range = slot.querySelector('.guided-range input[type=range]'); \
             const pills = [...slot.querySelectorAll('.guided-range .pill')]; \
             if (!range || pills.length === 0) return null; \
             pills[0].click(); \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               withinCard: slotBox.left >= cardBox.left - 0.5 && slotBox.right <= cardBox.right + 0.5, \
               noSmallBtn: card.querySelector('.btn.small') === null, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        cn_at["pageWidth"], width,
        "{look}: ControlNetPanel + GuidedRange widens the page: {cn_at}"
    );
    assert_eq!(
        cn_at["withinCard"], true,
        "{look}: ControlNet slot overflows its card: {cn_at}"
    );
    assert_eq!(
        cn_at["noSmallBtn"], true,
        "{look}: ControlNetPanel contains undefined .btn.small: {cn_at}"
    );

    // Verify GuidedRange out-of-range warning state triggers visually.
    let warn_at = page
        .until(
            "GuidedRange marks out-of-range values with warn state",
            "const range = document.querySelector('[data-cn-slot=\"0\"] .guided-range input[type=range]'); \
             range.value = '1.4'; \
             range.dispatchEvent(new Event('input', {bubbles: true})); \
             const host = range.closest('.guided-range'); \
             return host.dataset.warn === 'true' && host.textContent.includes('推奨外') \
               ? {pageWidth: document.documentElement.scrollWidth, warn: true} : null;",
            Value::Null,
        )
        .await;
    assert_eq!(
        warn_at["pageWidth"], width,
        "{look}: GuidedRange warn readout widens the page: {warn_at}"
    );
}

async fn assert_img2img_dialog(page: &Page, width: u32, look: &str) {
    // Open Img2ImgDialog from a finished picture and verify GuidedRange + modal layout.
    page.js("document.getElementById('tab-shelf').click();", Value::Null)
        .await;
    page.until(
        "finished picture opens in viewer",
        "const cell = document.querySelector('[data-region=finals] [data-cell][data-state=done]'); \
         if (!cell) return false; cell.click(); return true;",
        Value::Null,
    )
    .await;
    page.until(
        "viewer menu opens Img2ImgDialog",
        "const menuBtn = document.querySelector('[role=dialog] [data-menu]'); \
         if (!menuBtn) return false; \
         if (!document.querySelector('[data-img2img]')) { menuBtn.click(); return false; } \
         document.querySelector('[data-img2img]').click(); \
         return true;",
        Value::Null,
    )
    .await;
    let img2img_at = page
        .until(
            "Img2ImgDialog renders GuidedRange within viewport",
            "const dialog = document.querySelector('[role=dialog][aria-label=\"差分を作る (img2img)\"]'); \
             const range = dialog?.querySelector('#img2img-denoise'); \
             if (!dialog || !range) return null; \
             const box = dialog.getBoundingClientRect(); \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               inside: box.left >= 15.5 && box.right <= innerWidth - 15.5 && box.top >= 0 && box.bottom <= innerHeight, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        img2img_at["pageWidth"], width,
        "{look}: Img2ImgDialog widens the page: {img2img_at}"
    );
    assert_eq!(
        img2img_at["inside"], true,
        "{look}: Img2ImgDialog leaves the viewport: {img2img_at}"
    );
    page.keys(&[ESCAPE]).await;
}

async fn controlnet_and_guided_range_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    let hook = page
        .before_each_page(
            "(() => { \
               const sent = window.fetch; \
               window.fetch = async (input, init) => { \
                 const answer = await sent(input, init); \
                 if (!String(input).includes('/api/models')) return answer; \
                 const told = await answer.json(); \
                 told.models = told.models.map((model) => model.family === 'sdxl' \
                   ? {...model, available: true, missing: []} : model); \
                 told.controlnets = [{ \
                   id: 'sdxl-union', family: 'sdxl', name: 'SDXL Union ProMax', \
                   kind: 'union', types: ['openpose', 'depth', 'normal'], \
                   available: true, missing: [] \
                 }]; \
                 return new Response(JSON.stringify(told), \
                   {status: 200, headers: {'content-type': 'application/json'}}); \
               }; \
             })();",
        )
        .await;

    for (width, height, theme) in [(1280, 720, "dark"), (375, 812, "light"), (320, 640, "dark")] {
        let look = format!("{width}x{height} {theme}");
        page.look(theme, width, height).await;
        open(&page, &server).await;
        assert_controlnet_and_guided_range(&page, width, &look).await;
        assert_img2img_dialog(&page, width, &look).await;
    }

    page.forget(hook).await;
}

async fn assert_poses_screen_and_editor(page: &Page, server: &Server, width: u32, look: &str) {
    page.open(&server.url("/poses")).await;
    let poses_at = page
        .until(
            "PosesScreen loads and focuses h1",
            "const screen = document.querySelector('main[data-screen=poses] .poses-screen'); \
             const h1 = screen?.querySelector('.screen-bar h1'); \
             if (!screen || !h1 || screen.querySelector('.state .spinner')) return null; \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               h1Focused: document.activeElement === h1, \
               primaries: screen.querySelectorAll('.btn.primary').length, \
               smalls: screen.querySelectorAll('.btn.small').length, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        poses_at["pageWidth"], width,
        "{look}: PosesScreen widens the page: {poses_at}"
    );
    assert_eq!(
        poses_at["h1Focused"], true,
        "{look}: PosesScreen did not focus h1 on navigation: {poses_at}"
    );
    assert!(
        poses_at["primaries"].as_u64().unwrap_or(99) <= 1,
        "{look}: PosesScreen has multiple primary buttons: {poses_at}"
    );
    assert_eq!(
        poses_at["smalls"], 0,
        "{look}: PosesScreen has undefined .btn.small: {poses_at}"
    );

    // Open PoseEditor and verify layout & mode group separation.
    click(page, ".poses-screen button", "新しく 3D ポーズを作る").await;
    let editor_at = page
        .until(
            "PoseEditor renders cleanly",
            "const editor = document.querySelector('.pose-editor'); \
             const modeGroup = editor?.querySelector('[aria-label=編集モード]'); \
             if (!editor || !modeGroup) return null; \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               selectInModeGroup: modeGroup.querySelector('select') !== null, \
               hasModelSelect: editor.querySelector('[data-pose-model-select]') !== null, \
               primaries: document.querySelector('.poses-screen').querySelectorAll('.btn.primary').length, \
               smalls: editor.querySelectorAll('.btn.small').length, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        editor_at["pageWidth"], width,
        "{look}: PoseEditor widens the page: {editor_at}"
    );
    assert_eq!(
        editor_at["selectInModeGroup"], false,
        "{look}: PoseEditor still has select wedged in mode-group: {editor_at}"
    );
    assert_eq!(
        editor_at["hasModelSelect"], true,
        "{look}: PoseEditor missing model selector: {editor_at}"
    );
    assert_eq!(
        editor_at["primaries"], 1,
        "{look}: PoseEditor should have exactly 1 primary button: {editor_at}"
    );
    assert_eq!(
        editor_at["smalls"], 0,
        "{look}: PoseEditor has undefined .btn.small: {editor_at}"
    );
}

async fn assert_models3d_screen_and_modal(page: &Page, server: &Server, width: u32, look: &str) {
    page.open(&server.url("/models-3d")).await;
    let models_at = page
        .until(
            "Models3dScreen loads with 2 rows and focuses h1",
            "const screen = document.querySelector('main[data-screen=models3d] .models3d-screen'); \
             const h1 = screen?.querySelector('.screen-bar h1'); \
             if (!screen || !h1 || screen.querySelectorAll('[data-model3d-id]').length !== 2) return null; \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               h1Focused: document.activeElement === h1, \
               primaries: screen.querySelectorAll('.btn.primary').length, \
               smalls: screen.querySelectorAll('.btn.small').length, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        models_at["pageWidth"], width,
        "{look}: Models3dScreen widens the page: {models_at}"
    );
    assert_eq!(
        models_at["h1Focused"], true,
        "{look}: Models3dScreen did not focus h1 on navigation: {models_at}"
    );
    assert_eq!(
        models_at["primaries"], 1,
        "{look}: Models3dScreen should have at most 1 primary button: {models_at}"
    );
    assert_eq!(
        models_at["smalls"], 0,
        "{look}: Models3dScreen has undefined .btn.small: {models_at}"
    );

    // Open create Modal: verify shared aria-modal dialog, autofocus, layout, and Escape focus restore.
    page.js(
        "const btn = document.querySelector('[data-open-create-3d]'); btn.focus(); btn.click();",
        Value::Null,
    )
    .await;
    let modal_at = page
        .until(
            "Models3d create Modal opens with autofocus",
            "const dialog = document.querySelector('[role=dialog][aria-modal=true]'); \
             const input = dialog?.querySelector('input[type=text]'); \
             if (!dialog || !input || document.activeElement !== input) return null; \
             const box = dialog.getBoundingClientRect(); \
             return { \
               pageWidth: document.documentElement.scrollWidth, \
               inside: box.left >= 15.5 && box.right <= innerWidth - 15.5 && box.top >= 0 && box.bottom <= innerHeight, \
               smalls: dialog.querySelectorAll('.btn.small').length, \
             };",
            Value::Null,
        )
        .await;
    assert_eq!(
        modal_at["pageWidth"], width,
        "{look}: Models3d create Modal widens the page: {modal_at}"
    );
    assert_eq!(
        modal_at["inside"], true,
        "{look}: Models3d create Modal leaves the viewport: {modal_at}"
    );
    assert_eq!(
        modal_at["smalls"], 0,
        "{look}: Models3d create Modal has undefined .btn.small: {modal_at}"
    );
    page.keys(&[ESCAPE]).await;
    page.until(
        "Models3d create Modal closes and restores focus",
        "return document.querySelector('[role=dialog]') === null \
            && document.activeElement === document.querySelector('[data-open-create-3d]');",
        Value::Null,
    )
    .await;
}

async fn poses_and_models3d_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    let hook = page
        .before_each_page(
            "(() => { \
               const sent = window.fetch; \
               window.fetch = async (input, init) => { \
                 const url = String(input); \
                 if (url.startsWith('/api/models-3d') && (!init || (init.method ?? 'GET') === 'GET')) { \
                   return new Response(JSON.stringify({ \
                     models: [ \
                       { id: 1, name: 'Alice 3D', reading: 'ありす', character_id: null, source_picture: null, source_turnaround: null, mesh_backend: 'trellis2', rig_backend: 'unirig', format: 'fbx', rigged: true, has_raw: true, state: 'ready', error: null, created: 1, updated: 1 }, \
                       { id: 2, name: 'Bob 3D', reading: 'ぼぶ', character_id: null, source_picture: null, source_turnaround: null, mesh_backend: 'import', rig_backend: 'none', format: 'vrm', rigged: true, has_raw: false, state: 'ready', error: null, created: 1, updated: 1 } \
                     ] \
                   }), {status: 200, headers: {'content-type': 'application/json'}}); \
                 } \
                 return sent(input, init); \
               }; \
             })();",
        )
        .await;

    for (width, height, theme) in [
        (1440, 900, "dark"),
        (1280, 720, "light"),
        (375, 812, "dark"),
        (320, 640, "light"),
    ] {
        let look = format!("{width}x{height} {theme}");
        page.look(theme, width, height).await;
        assert_poses_screen_and_editor(&page, &server, width, &look).await;
        assert_models3d_screen_and_modal(&page, &server, width, &look).await;
    }

    page.forget(hook).await;
}

const EDIT_WORKBENCH_JS: &str = "(() => { \
  const sent = window.fetch; \
  window.fetch = async (input, init) => { \
    const url = String(input); \
    if (url.includes('/api/models')) { \
      const answer = await sent(input, init); \
      const told = await answer.json(); \
      told.inpaint = true; \
      told.models = told.models.map((m) => (m.pictures ?? 0) > 0 \
        ? {...m, available: true, missing: []} : m); \
      told.tools = [ \
        {id: 'sr', kind: 'kandinsky-imagesr', does: 'upscale', name: 'Kandinsky ImageSR 2.0', available: true, missing: [], nodes: true}, \
        {id: 'ben3', kind: 'ben3', does: 'cutout', name: 'BEN3', available: true, missing: [], nodes: true}, \
        {id: 'ta', kind: 'minimini-h3-turnaround', does: 'turnaround', name: 'MiniMini-H3 360°', available: true, missing: [], nodes: true}, \
        {id: 'vggt', kind: 'vggt-geometry', does: 'vggt', name: 'VGGT 1B', available: true, missing: [], nodes: true} \
      ]; \
      return new Response(JSON.stringify(told), {status: 200, headers: {'content-type': 'application/json'}}); \
    } \
    if (url.startsWith('/api/turnarounds') && (!init || (init.method ?? 'GET') === 'GET')) { \
      if (url.includes('/frames/')) return sent('/api/finals/1/small'); \
      return new Response(JSON.stringify({turnarounds: [{ \
        id: 12, source_picture: 1, state: 'done', video_file: null, \
        frames: ['f0.png', 'f1.png', 'f2.png', 'f3.png'], frame_count: 4, \
        cutout: true, run_vggt: false, seed: 777, vggt_state: 'idle', \
        vggt_cameras_file: null, vggt_pointcloud_file: null, error: null, created: 1, updated: 2 \
      }]}), {status: 200, headers: {'content-type': 'application/json'}}); \
    } \
    return sent(input, init); \
  }; \
})();";

async fn edit_workbench_modes_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    let hook = page.before_each_page(EDIT_WORKBENCH_JS).await;
    for (width, height, theme) in [
        (1440, 900, "dark"),
        (1280, 720, "light"),
        (375, 812, "dark"),
        (320, 640, "light"),
    ] {
        let look = format!("{width}x{height} {theme}");
        page.look(theme, width, height).await;
        page.open(&server.url("/edit")).await;
        page.until(
            "edit workbench modes and shelf picture render",
            "const cell = document.querySelector('[data-region=finals] [data-cell][data-state=done]'); \
             return document.querySelectorAll('[data-edit-mode]').length === 6 && cell !== null;",
            Value::Null,
        )
        .await;
        page.js(
            "document.querySelector('[data-region=finals] [data-cell][data-state=done]')?.focus();",
            Value::Null,
        )
        .await;
        page.keys(&["a"]).await;
        for mode in [
            "instruction",
            "cutout",
            "upscale",
            "turnaround",
            "img2img",
            "inpaint",
        ] {
            page.js(
                "document.querySelector(`[data-edit-mode=\"${arguments[0]}\"]`)?.click();",
                json!([mode]),
            )
            .await;
            let at = page
                .until(
                    "edit mode switches cleanly",
                    "const btn = document.querySelector(`[data-edit-mode=\"${arguments[0]}\"]`); \
                     if (!btn || btn.getAttribute('aria-pressed') !== 'true') return null; \
                     const modes = [...document.querySelectorAll('[data-edit-mode]')]; \
                     const clipped = modes.some((m) => m.scrollWidth > m.clientWidth + 1); \
                     const primaries = [...document.querySelectorAll('.btn.primary')] \
                       .filter((el) => el.getClientRects().length > 0).length; \
                     const hasTa = !!document.querySelector('[aria-label=\"360度ターンアラウンド一覧\"]'); \
                     return { pageWidth: document.documentElement.scrollWidth, clipped, primaries, hasTa };",
                    json!([mode]),
                )
                .await;
            assert!(
                at["pageWidth"].as_u64().unwrap() <= u64::from(width),
                "{look} ({mode}): horizontal overflow: {at}"
            );
            assert_eq!(
                at["clipped"], false,
                "{look} ({mode}): mode tab label truncated: {at}"
            );
            assert_eq!(
                at["primaries"], 1,
                "{look} ({mode}): expected single visible .btn.primary: {at}"
            );
            assert_eq!(
                at["hasTa"],
                mode == "turnaround",
                "{look} ({mode}): turnaround panel visibility mismatch: {at}"
            );
        }
    }
    page.forget(hook).await;
}

/// Imports a small solid-colour PNG onto the shelf and returns its finished picture ID.
async fn import_test_picture(http: &reqwest::Client, server: &Server, name: &str) -> i64 {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 32, 32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels: Vec<u8> = (0..32 * 32).flat_map(|_| [40_u8, 90, 160]).collect();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    let answer = http
        .post(server.url(&format!("/api/imports?name={name}")))
        .header("content-type", "image/png")
        .body(out)
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "import {name}");
    answer.json::<Value>().await.unwrap()["id"]
        .as_i64()
        .unwrap()
}

/// Clicks the centre of the first element matching `selector` with mouse `button` (0 left, 2 right).
async fn pointer_click(page: &Page, selector: &str, button: u8) {
    let at = page
        .js(
            "const el = document.querySelector(arguments[0]); \
             if (!el) return null; \
             el.scrollIntoView({block: 'center', inline: 'center'}); \
             const r = el.getBoundingClientRect(); \
             return [Math.round(r.left + r.width / 2), Math.round(r.top + r.height / 2)];",
            json!([selector]),
        )
        .await;
    let x = at[0].as_i64().unwrap();
    let y = at[1].as_i64().unwrap();
    page.pointer(&[
        json!({"type": "pointerMove", "duration": 0, "x": x, "y": y}),
        json!({"type": "pointerDown", "button": button}),
        json!({"type": "pointerUp", "button": button}),
    ])
    .await;
}

/// Opens a protected picture in the viewer, clicks delete, and checks the 409 alert without confirmation.
async fn assert_viewer_delete_refused(page: &Page, id: i64) {
    pointer_click(
        page,
        &format!("[data-region=finals] [data-cell][data-id='{id}']"),
        0,
    )
    .await;
    page.until(
        "viewer opens for protected picture",
        "return document.querySelector('[role=dialog] [data-delete]') !== null;",
        Value::Null,
    )
    .await;
    pointer_click(page, "[role=dialog] [data-delete]", 0).await;
    page.until(
        "409 alert appears in viewer without confirmation",
        "const alert = document.querySelector('[role=dialog] [role=alert]'); \
         return alert !== null && alert.textContent.includes('消せません') \
            && document.querySelector('[role=dialog] .confirm') === null;",
        Value::Null,
    )
    .await;
    page.keys(&[ESCAPE]).await;
    page.until(
        "viewer closes after protected refusal",
        "return document.querySelector('[aria-modal=true]') === null;",
        Value::Null,
    )
    .await;
}

/// Opens a shelf picture in the viewer and verifies immediate deletion closes the viewer cleanly.
async fn assert_viewer_delete_removes(page: &Page, id: i64) {
    pointer_click(
        page,
        &format!("[data-region=finals] [data-cell][data-id='{id}']"),
        0,
    )
    .await;
    page.until(
        "viewer opens for shelf picture",
        "return document.querySelector('[role=dialog] [data-delete]') !== null;",
        Value::Null,
    )
    .await;
    pointer_click(page, "[role=dialog] [data-delete]", 0).await;
    page.until(
        "picture is deleted immediately and viewer closes",
        "return document.querySelector('[aria-modal=true]') === null \
            && document.querySelector('.scrim') === null \
            && document.querySelector(`[data-region=finals] [data-cell][data-id='${arguments[0]}']`) === null;",
        json!([id]),
    )
    .await;
}

/// Right-clicks a shelf picture and verifies immediate deletion from the context menu.
async fn assert_menu_delete_removes(page: &Page, id: i64) {
    pointer_click(
        page,
        &format!("[data-region=finals] [data-cell][data-id='{id}']"),
        2,
    )
    .await;
    page.until(
        "context menu opens with delete item",
        "return document.querySelector('[role=menu] [data-delete-final]') !== null;",
        Value::Null,
    )
    .await;
    pointer_click(page, "[role=menu] [data-delete-final]", 0).await;
    page.until(
        "picture is deleted immediately from context menu",
        "return document.querySelector('[role=menu]') === null \
            && document.querySelector('[aria-modal=true]') === null \
            && document.querySelector(`[data-region=finals] [data-cell][data-id='${arguments[0]}']`) === null;",
        json!([id]),
    )
    .await;
}

async fn shelf_consecutive_deletes(page: Arc<Page>, server: Arc<Server>) {
    let http = reqwest::Client::new();
    let protected = import_test_picture(&http, &server, "del-protected.png").await;
    let viewer_1 = import_test_picture(&http, &server, "del-viewer-1.png").await;
    let viewer_2 = import_test_picture(&http, &server, "del-viewer-2.png").await;
    let menu_1 = import_test_picture(&http, &server, "del-menu-1.png").await;
    let menu_2 = import_test_picture(&http, &server, "del-menu-2.png").await;
    let kept = http
        .put(server.url(&format!("/api/album/{protected}")))
        .send()
        .await
        .unwrap();
    assert_eq!(kept.status(), 200, "put protected picture in album");

    let hook = page
        .before_each_page(
            "window.__shelfDelErrors = []; \
             window.addEventListener('error', (e) => window.__shelfDelErrors.push(e.message)); \
             window.addEventListener('unhandledrejection', (e) => window.__shelfDelErrors.push(String(e.reason)));",
        )
        .await;

    page.open(&server.url("/shelf")).await;
    page.until(
        "shelf shows all imported test pictures",
        "return arguments[0].every((id) => \
             document.querySelector(`[data-region=finals] [data-cell][data-id='${id}']`) !== null);",
        json!([[protected, viewer_1, viewer_2, menu_1, menu_2]]),
    )
    .await;

    assert_viewer_delete_refused(&page, protected).await;
    assert_viewer_delete_removes(&page, viewer_1).await;
    assert_viewer_delete_removes(&page, viewer_2).await;
    assert_menu_delete_removes(&page, menu_1).await;
    assert_menu_delete_removes(&page, menu_2).await;

    let errors = page
        .js("return window.__shelfDelErrors;", Value::Null)
        .await;
    assert_eq!(errors, json!([]), "unexpected browser errors: {errors}");

    // Clean up protected picture so the shared server retains its initial state.
    page.forget(hook).await;
    let out = http
        .delete(server.url(&format!("/api/album/{protected}")))
        .send()
        .await
        .unwrap();
    assert_eq!(out.status(), 204, "remove protected picture from album");
    let gone = http
        .delete(server.url(&format!("/api/finals/{protected}")))
        .send()
        .await
        .unwrap();
    assert_eq!(gone.status(), 204, "delete cleaned-up picture");
}

const CONTROL: &str = "Control";

// ---- running them ----

/// What `path` of the server answers once `holds` of it, waiting [`server::PATIENCE`] at most.
async fn until(server: &Server, path: &str, holds: impl Fn(&Value) -> bool) -> Value {
    let http = reqwest::Client::new();
    let deadline = Instant::now() + server::PATIENCE;
    while Instant::now() < deadline {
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

/// Has the server hold a gacha of three landscape pictures, all drawn, with the finished
/// picture of the first; then one of seven squares: four drawn, one failed, one being drawn
/// and one waiting, and the finished pictures of the four drawn.
/// The words of the user's own the page offers without a dictionary: an override for the
/// settings to list, tags for the completion, more than a low window holds and one long enough
/// to wrap in a narrow field, and a prompt set.
async fn words(http: &reqwest::Client, server: &Server) {
    // a tag of the user's own, for the settings to list (no dictionary is fetched)
    let answer = http
        .put(server.url("/api/tags/overrides"))
        .json(&json!({"name": "morning_sky", "ja": "朝の空", "reading": "あさのそら"}))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200, "the override is kept");

    // tags of the user's own, which the completion offers without a dictionary: more than a
    // low window holds, and one long enough to wrap in a narrow field
    for (name, ja) in [
        ("sea_breeze", "潮風"),
        ("sea_cliff", "海の崖"),
        ("sea_foam", "波の泡"),
        ("sea_fog", "海霧"),
        ("sea_glass", "シーグラス"),
        ("sea_spray", "しぶき"),
        ("seashell", "貝殻"),
        (
            "lighthouse_on_a_cliff_by_the_sea_at_dusk",
            "夕暮れの崖の灯台",
        ),
    ] {
        let answer = http
            .put(server.url("/api/tags/overrides"))
            .json(&json!({"name": name, "ja": ja}))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status(), 200, "{name} is kept");
    }

    // a prompt set, which the completion offers without a dictionary
    let answer = http
        .post(server.url("/api/sets"))
        .json(&json!({"label": "Seaside", "reading": "うみべ", "body": "sunset, ocean"}))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 201, "the set is kept");
}

async fn prepare(painter: &Painter, server: &Server) {
    let http = reqwest::Client::new();
    let ask = |body: Value| {
        let request = http.post(server.url("/api/gachas")).json(&body);
        async move {
            let gacha: Value = request.send().await.unwrap().json().await.unwrap();
            gacha
        }
    };
    let final_of = |candidate: Value| {
        let request = http
            .post(server.url("/api/finals"))
            .json(&json!({"candidate": candidate}));
        async move {
            let answer = request.send().await.unwrap();
            assert_eq!(answer.status(), 201, "the finished picture is asked for");
        }
    };
    let done = |gacha: &Value, n: usize| {
        gacha["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["state"] == "done")
            .count()
            == n
    };
    let finals_done = |n: usize| {
        move |finals: &Value| {
            finals["finals"]
                .as_array()
                .is_some_and(|all| all.iter().filter(|f| f["state"] == "done").count() == n)
        }
    };

    let wide = ask(
        json!({"model": "anima-turbo-v1.2", "positive": "a stone viaduct in a green valley",
        "width": WIDE.0, "height": WIDE.1, "count": WIDE_DRAWN, "seed": 100}),
    )
    .await;
    painter.let_through(WIDE_DRAWN);
    let wide = until(server, &format!("/api/gachas/{}", wide["id"]), |gacha| {
        done(gacha, WIDE_DRAWN)
    })
    .await;
    final_of(wide["candidates"][0]["id"].clone()).await;
    painter.let_through(1);
    until(server, "/api/finals", finals_done(1)).await;

    words(&http, server).await;

    // the seeds follow the first, 1
    painter.fail(1 + DRAWN as u64);
    let gacha = ask(
        json!({"model": "anima-turbo-v1.2", "positive": "a lighthouse on a cliff at dusk",
        "count": CANDIDATES, "seed": 1}),
    )
    .await;
    let path = format!("/api/gachas/{}", gacha["id"]);
    painter.let_through(DRAWN);
    let gacha = until(server, &path, |gacha| done(gacha, DRAWN)).await;
    // the finished pictures go before the drafts that wait, after the one being drawn
    for candidate in &gacha["candidates"].as_array().unwrap()[..DRAWN] {
        final_of(candidate["id"].clone()).await;
    }
    painter.let_through(1 + DRAWN);
    until(server, "/api/finals", finals_done(FINALS)).await;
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

/// The catalog the page tests run against: two Anima models, an SDXL model, and an edit model.
fn page_catalog() -> String {
    let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    format!(
        "\
files:
  diffusion_models/anima-turbo-v1.2.safetensors:
    url: https://example.com/anima-turbo-v1.2.safetensors
    sha256: {sum}
    size: 100
    role: model
  diffusion_models/anima-aesthetic-v1.1.safetensors:
    url: https://example.com/anima-aesthetic-v1.1.safetensors
    sha256: {sum}
    size: 100
    role: model
  text_encoders/qwen_3_06b_base.safetensors:
    url: https://example.com/qwen_3_06b_base.safetensors
    sha256: {sum}
    size: 100
    role: text_encoder
  vae/qwen_image_vae.safetensors:
    url: https://example.com/qwen_image_vae.safetensors
    sha256: {sum}
    size: 100
    role: vae
  checkpoints/sample-sdxl.safetensors:
    url: https://example.com/sample-sdxl.safetensors
    sha256: {sum}
    size: 100
    role: model
  diffusion_models/p-image.safetensors:
    url: https://example.com/p-image.safetensors
    sha256: {sum}
    size: 100
    role: model
  diffusion_models/qwen-edit.safetensors:
    url: https://example.com/qwen-edit.safetensors
    sha256: {sum}
    size: 100
    role: model
models:
  - id: anima-turbo-v1.2
    family: anima
    name: Anima Turbo
    files:
      - path: diffusion_models/anima-turbo-v1.2.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: anima-aesthetic-v1.1
    family: anima
    name: Anima Aesthetic
    files:
      - path: diffusion_models/anima-aesthetic-v1.1.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: sample-sdxl
    family: sdxl
    name: Sample SDXL
    files:
      - path: checkpoints/sample-sdxl.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: p-image-oss
    family: p-h3-image
    name: P-Image-OSS
    files:
      - path: diffusion_models/p-image.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    sigmas: [1.0, 0.5, 0.0]
  - id: qwen-image-2.1
    family: qwen-image-2.1
    name: Qwen-Image 2.1
    files:
      - path: diffusion_models/qwen-edit.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: euler, scheduler: simple}}
"
    )
}

/// One prepared desk server backed by its own temporary directory and stand-in ComfyUI.
struct Site {
    _home: tempfile::TempDir,
    _painter: Painter,
    server: Arc<Server>,
}

impl Site {
    async fn start() -> Self {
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
                // the nodes an inpaint is drawn with, so that the page lets one be asked for
                ("InpaintCropImproved", "image", &["IMAGE"]),
                ("InpaintStitchImproved", "stitcher", &["STITCHER"]),
            ],
            true,
        )
        .await;
        let catalog = home.path().join("catalog.yaml");
        std::fs::write(&catalog, page_catalog()).unwrap();
        let settings = home.path().join("settings.yaml");
        std::fs::write(
            &settings,
            format!(
                "comfyui: {}\ncatalogs:\n  - catalog.yaml\n",
                painter.address
            ),
        )
        .unwrap();
        let server = Arc::new(Server::start(home.path(), |command| {
            command.arg("--config").arg(&settings);
        }));
        prepare(&painter, &server).await;
        Self {
            _home: home,
            _painter: painter,
            server,
        }
    }
}

/// Runs a single page test inside a fresh isolated `BrowserContext` while holding a concurrency
/// permit on `limit`.
async fn run_one(
    title: &'static str,
    test: fn(Arc<Page>, Arc<Server>) -> Run,
    browser: Arc<Browser>,
    server: Arc<Server>,
    limit: Arc<Semaphore>,
) -> (&'static str, Result<(), tokio::task::JoinError>, f64) {
    let _permit = limit.acquire_owned().await.unwrap();
    let page = Arc::new(browser.new_page().await);
    // each test begins in an isolated BrowserContext on the server's origin,
    // in a 1280 by 720 light window
    page.open(&server.url("/healthz")).await;
    page.look("light", 1280, 720).await;
    let began = Instant::now();
    let ran = tokio::spawn(test(Arc::clone(&page), Arc::clone(&server))).await;
    let took = began.elapsed().as_secs_f64();
    page.close().await;
    (title, ran, took)
}

/// Runs the chosen read-only and mutating page tests against a single shared browser,
/// returning the titles of any tests that failed.
async fn run_all(read_only: &[&Test], mutating: &[&Test]) -> Vec<&'static str> {
    let (browser, shared_site, mutating_site) = tokio::join!(
        Browser::start(),
        async {
            if read_only.is_empty() {
                None
            } else {
                Some(Site::start().await)
            }
        },
        async {
            if mutating.is_empty() {
                None
            } else {
                Some(Site::start().await)
            }
        },
    );
    let browser = Arc::new(browser);
    let limit = Arc::new(Semaphore::new(CONCURRENCY));

    let mut handles = Vec::with_capacity(read_only.len());
    if let Some(site) = &shared_site {
        for &&(title, test) in read_only {
            handles.push(tokio::spawn(run_one(
                title,
                test,
                Arc::clone(&browser),
                Arc::clone(&site.server),
                Arc::clone(&limit),
            )));
        }
    }
    let mutating_handle = mutating_site.as_ref().map(|site| {
        let browser = Arc::clone(&browser);
        let server = Arc::clone(&site.server);
        let limit = Arc::clone(&limit);
        let tests: Vec<Test> = mutating.iter().copied().copied().collect();
        tokio::spawn(async move {
            let mut outcomes = Vec::with_capacity(tests.len());
            for (title, test) in tests {
                outcomes.push(
                    run_one(
                        title,
                        test,
                        Arc::clone(&browser),
                        Arc::clone(&server),
                        Arc::clone(&limit),
                    )
                    .await,
                );
            }
            outcomes
        })
    });

    let mut failed = Vec::new();
    for handle in handles {
        let (title, ran, took) = handle.await.unwrap();
        report(title, ran, took, &mut failed);
    }
    if let Some(handle) = mutating_handle {
        for (title, ran, took) in handle.await.unwrap() {
            report(title, ran, took, &mut failed);
        }
    }
    Arc::try_unwrap(browser).ok().unwrap().close().await;
    drop(shared_site);
    drop(mutating_site);
    failed
}

fn report(
    title: &'static str,
    ran: Result<(), tokio::task::JoinError>,
    took: f64,
    failed: &mut Vec<&'static str>,
) {
    match ran {
        Ok(()) => println!("test {title} ... ok ({took:.2}s)"),
        Err(error) => {
            println!("test {title} ... FAILED: {}", said(&*error.into_panic()));
            failed.push(title);
        }
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let chosen = chosen(&args);
    let read_only: Vec<&Test> = READ_ONLY.iter().filter(|test| chosen(test.0)).collect();
    let mutating: Vec<&Test> = MUTATING.iter().filter(|test| chosen(test.0)).collect();
    if args.iter().any(|arg| arg == "--list") {
        for (title, _) in read_only.iter().chain(mutating.iter()) {
            println!("{title}: test");
        }
        return std::process::ExitCode::SUCCESS;
    }
    let total = read_only.len() + mutating.len();
    println!("\nrunning {total} tests");
    if total == 0 {
        return std::process::ExitCode::SUCCESS;
    }
    let began = Instant::now();
    let failed = run_all(&read_only, &mutating).await;
    let seconds = began.elapsed().as_secs_f64();
    if failed.is_empty() {
        println!("\ntest result: ok. {total} passed; 0 failed; finished in {seconds:.2}s\n");
        std::process::ExitCode::SUCCESS
    } else {
        println!("\nfailures:");
        for title in &failed {
            println!("    {title}");
        }
        println!(
            "\ntest result: FAILED. {} passed; {} failed; finished in {seconds:.2}s\n",
            total - failed.len(),
            failed.len()
        );
        std::process::ExitCode::from(101)
    }
}
