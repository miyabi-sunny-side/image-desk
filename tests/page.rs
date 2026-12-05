//! The page of the real binary in a real browser, for what only a browser's engine shows:
//! where things lie and how big they are, what overflows, and the colours the theme resolves
//! to. The rest of the page is tested in jsdom (client/src/**/*.test.ts).
//!
//! One browser and one server: the tests run one after another, in the order they are
//! written, each on a page of no state in a window of 1280 by 720 in the light. The server
//! draws with a stand-in for ComfyUI, and holds what the tests look at, made once before them:
//! a gacha of three landscape candidates, all drawn, and the finished picture of the first; then
//! one of seven squares, four drawn, one failed, one being drawn and one waiting, and the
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
#[path = "support/painter_held.rs"]
mod painter_held;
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
        "the header and the model list span four windows in the dark and the light, the screens used day to day beside the name in a wide one and in the menu in a narrow one, clear of what stands, and the page stays within them",
        header_in_the_windows
    ),
    test!(
        "the menu hangs from its button, and the theme chosen outlasts a reload",
        menu_and_theme
    ),
    test!(
        "the candidates lie 8px apart in columns of 128px, of the shape of their gacha whether drawn or not, beside the form on a wide window and below it on a narrow one",
        candidates_in_the_windows
    ),
    test!(
        "the finished pictures run on in one row 128px high at the head of the pictures, each of its shape, and never widen the page",
        finals_in_the_windows
    ),
    test!(
        "the keys move a row down and up as the grids are laid out, into the strip of the finished pictures, and open a draft at its own size within the window",
        keys_in_the_grid
    ),
    test!(
        "the keys are never left under the header as Tab and Shift+Tab go through the page",
        focus_clear_of_the_header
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
        "the settings stand in one column within the window, stay on a reload, and Back goes to the gachas",
        settings_in_the_windows
    ),
    test!(
        "the candidates open under the caret's line within the window, also at its right edge, for an item that wraps, in a field scrolled, near its bottom and in a low window, and a candidate chosen is undone",
        candidates_by_the_caret
    ),
    test!(
        "the text sent keeps its place, so that the draw button does not move with what is written or the model",
        sent_text_in_its_place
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
        "the draw button of an empty form is in a window of 1280 by 720 without scrolling",
        draw_button_in_a_low_window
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
        "the panel of the words leaves nothing under it, lets the menu open over it, and at 375 lets the end of the page and a cell the keys are on come above it",
        nothing_under_the_panel
    ),
    test!(
        "a gacha drawn from a narrow window is brought into view, with the keys on its first cell",
        drawn_in_a_narrow_window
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
        json!([DRAWN + WIDE_DRAWN, FINALS]),
    )
    .await;
}

/// Where the header and its controls lie, how wide the page is, and its background; where the
/// column of the form lies in the page, and the model list in it. Of the controls, those shown:
/// the screens beside the name each with where it lies and whether it is the one shown, what
/// stands (the queue held) with where it lies, how many lines it takes and whether it is cut
/// short, and whether the pair of the desks is at the head of the form.
const HEADER_JS: &str = "
const box = (selector) => document.querySelector(selector).getBoundingClientRect();
const shown = (element) => element !== null && element.getClientRects().length > 0;
const header = box('header');
const title = box('header .title');
const menu = box('header .icon-btn');
const page = box('main');
const side = box('aside.side');
const picker = box('main select');
const told = document.querySelector('header .activity');
return {
  pageWidth: document.documentElement.scrollWidth,
  header: [header.top, header.width, header.height],
  titleLeft: title.left,
  title: [title.left, title.right, title.top, title.bottom],
  menu: [innerWidth - menu.right, menu.width, menu.height],
  menuLeft: menu.left,
  controls: [...document.querySelectorAll('header a, header button')].filter(shown).length,
  screens: [...document.querySelectorAll('nav.primary-nav a')].filter(shown).map((link) => {
    const at = link.getBoundingClientRect();
    return [link.textContent.trim(), link.getAttribute('aria-current'),
      at.left, at.right, at.top, at.bottom];
  }),
  told: told === null ? null : (() => {
    const at = told.getBoundingClientRect();
    const line = parseFloat(getComputedStyle(told).lineHeight);
    const button = told.querySelector('button');
    return {text: told.textContent.trim(), at: [at.left, at.right, at.top, at.bottom],
      lines: Math.round(button.getBoundingClientRect().height / line),
      cut: button.scrollWidth > button.clientWidth};
  })(),
  tabs: shown(document.querySelector('.desk-tabs')),
  background: getComputedStyle(document.body).backgroundColor,
  side: [side.left - page.left, page.right - side.right, side.width],
  picker: [picker.left - side.left, side.right - picker.right, picker.height],
};";

/// The screens that stand beside the name in a wide window, in their order.
const PRIMARY: [&str; 6] = ["ガチャ", "加工", "棚", "アルバム", "キャラクター", "LoRA"];
/// The screens the menu alone leads to, in their order.
const OTHERS: [&str; 5] = [
    "型と流れ",
    "プロンプトセット",
    "プロンプト履歴",
    "受信箱",
    "設定",
];

/// Checks that what the header holds at `at` lies in one row within it, each after the one
/// before and none over another: the name, the screens beside it (in a wide window), what
/// stands (when anything does) and the menu button.
fn assert_in_a_row(at: &Value, width: u32, look: &str) {
    let mut row = vec![("the name".to_owned(), numbers(&at["title"]))];
    let screens = at["screens"].as_array().unwrap();
    let names: Vec<&str> = screens.iter().map(|one| one[0].as_str().unwrap()).collect();
    if width >= 1024 {
        assert_eq!(
            names, PRIMARY,
            "{look}: the screens used day to day are not beside the name: {at}"
        );
        let marked: Vec<&str> = screens
            .iter()
            .filter(|one| one[1] == "page")
            .map(|one| one[0].as_str().unwrap())
            .collect();
        assert_eq!(
            marked,
            ["ガチャ"],
            "{look}: the screen shown is not the one marked: {at}"
        );
    } else {
        assert!(
            names.is_empty(),
            "{look}: a narrow window has screens beside the name: {at}"
        );
    }
    for one in screens {
        let place = numbers(&json!([one[2], one[3], one[4], one[5]]));
        row.push((one[0].as_str().unwrap().to_owned(), place));
    }
    if !at["told"].is_null() {
        assert_eq!(
            at["told"]["lines"], 1,
            "{look}: what stands is told in more than a line: {at}"
        );
        row.push(("what stands".to_owned(), numbers(&at["told"]["at"])));
    }
    let menu = at["menuLeft"].as_f64().unwrap();
    row.push(("the menu".to_owned(), vec![menu, menu + 36.0, 0.0, 48.0]));
    for (name, place) in &row {
        assert!(
            place[2] >= 0.0 && place[3] <= 48.0 && place[1] > place[0],
            "{look}: {name} is not within the 48px of the header: {at}"
        );
    }
    for pair in row.windows(2) {
        assert!(
            pair[1].1[0] >= pair[0].1[1] - 0.5,
            "{look}: {} lies over {}: {at}",
            pair[1].0,
            pair[0].0
        );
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
            // the name and the menu, with the six screens between them in a wide window
            assert_eq!(
                at["controls"],
                if width >= 1024 { 8 } else { 2 },
                "{look}: the header holds other than the name, its screens and the menu: {at}"
            );
            assert_in_a_row(&at, width, &look);
            // the desks are in the header of a wide window, and not at the head of its form too
            assert_eq!(
                at["tabs"],
                width < 1024,
                "{look}: the pair of the desks is not where the header has none: {at}"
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
    standing_in_the_header(&page, &server).await;
}

/// What stands (the queue held) is told between the screens and the menu, over neither, also
/// in the narrowest of the wide windows and of the narrow ones.
async fn standing_in_the_header(page: &Page, server: &Server) {
    let http = reqwest::Client::new();
    let held = http
        .put(server.url("/api/hold"))
        .json(&json!({"by": "page", "reason": "the header is measured"}))
        .send()
        .await
        .unwrap();
    assert_eq!(held.status(), 200, "the queue is held");
    let mut measured = Vec::new();
    for (width, height) in [(1280, 720), (1024, 768), (320, 640)] {
        page.look("light", width, height).await;
        open(page, server).await;
        page.until(
            "the header tells that the queue is held",
            "return document.querySelector('header .standing button');",
            Value::Null,
        )
        .await;
        measured.push((width, height, page.js(HEADER_JS, Value::Null).await));
    }
    // the queue goes on for the tests after this one, whatever was measured
    let lifted = http
        .delete(server.url("/api/hold?by=page"))
        .send()
        .await
        .unwrap();
    assert_eq!(lifted.status(), 200, "the hold is lifted");
    for (width, height, at) in measured {
        let look = format!("{width}x{height} with the queue held");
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
            at["told"]["text"], "待機列を停止中",
            "{look}: the header does not tell that the queue is held: {at}"
        );
        assert_eq!(
            at["told"]["cut"], false,
            "{look}: what stands is cut short where there is room for it: {at}"
        );
        assert_in_a_row(&at, width, &look);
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
  inside: menu.bottom <= innerHeight,
  items: [...document.querySelectorAll('nav.menu button')]
    .filter((item) => item.getClientRects().length > 0)
    .map((item) => item.textContent.trim()),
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
        // every screen is reached: a narrow window has those of the header in the menu, a
        // wide one does not list them again
        let mut items = vec!["テーマ設定", "キー操作"];
        if width < 1024 {
            items.extend(PRIMARY);
        }
        items.extend(OTHERS);
        assert_eq!(
            at["items"],
            json!(items),
            "{look}: the menu does not list the screens the header leaves to it: {at}"
        );
        assert_eq!(
            at["inside"], true,
            "{look}: the menu leaves the window: {at}"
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

/// Where the column of the form and the pictures lie, and each gacha: its head, and its cells
/// with where they stand; where the reason a candidate failed lies in its cell.
const GRID_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const side = box(document.querySelector('aside.side'));
const pictures = box(document.querySelector('.pictures'));
const gachas = [...document.querySelectorAll('[data-gacha]')].map((gacha) => {
  const head = box(gacha.querySelector('.head'));
  const cells = [...gacha.querySelectorAll('[data-cell]')].map((cell) => {
    const at = box(cell);
    return [at.left, at.top, at.width, at.height, cell.dataset.state];
  });
  return {head: [head.left, head.right], width: box(gacha).width, cells};
});
const failed = document.querySelector('[data-cell][data-state=failed]');
const reason = box(failed.querySelector('.why'));
const cell = box(failed);
return {
  why: [reason.left - cell.left, cell.right - reason.right, cell.bottom - reason.bottom],
  pageWidth: document.documentElement.scrollWidth,
  side: [side.left, side.top, side.width, side.bottom],
  pictures: [pictures.left, pictures.top],
  gachas,
};";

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
            let at = page.js(GRID_JS, Value::Null).await;
            assert_eq!(
                at["pageWidth"], width,
                "{look}: the page is wider than the window: {at}"
            );
            let why = numbers(&at["why"]);
            assert!(
                why[0] >= -0.5 && why[1] >= -0.5 && why[2] >= -0.5,
                "{look}: the reason a candidate failed leaves its cell: {at}"
            );
            // the squares, the last asked for, first; then the landscape pictures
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
                let grid = gacha["width"].as_f64().unwrap();
                // three to a row where three columns of 128px do not fit
                let wide = if grid >= 3.0 * 128.0 + 16.0 {
                    128.0
                } else {
                    (grid - 16.0) / 3.0
                };
                let high = wide * shape.1 / shape.0;
                for cell in &cells {
                    let (w, h) = (cell[2].as_f64().unwrap(), cell[3].as_f64().unwrap());
                    assert!(
                        near(w, wide) && near(h, high),
                        "{look}: a cell, drawn or not, is not {wide} by {high}: {at}"
                    );
                }
                let gap = cells[1][0].as_f64().unwrap() - cells[0][0].as_f64().unwrap() - wide;
                assert!(near(gap, 8.0), "{look}: the cells are not 8px apart: {at}");
                let first_row: Vec<&&Value> = cells
                    .iter()
                    .filter(|c| near(c[1].as_f64().unwrap(), cells[0][1].as_f64().unwrap()))
                    .collect();
                // the columns the grid makes, whatever cells it has
                let tracks = (1..=16)
                    .filter(|&n| f64::from(n) * (wide + 8.0) - 8.0 <= grid + 0.5)
                    .count();
                assert_eq!(
                    first_row.len(),
                    tracks.min(cells.len()),
                    "{look}: a row does not hold what fits: {at}"
                );
                // the head of the gacha ends where the columns do: the heads line up
                let column_end = cells[0][0].as_f64().unwrap()
                    + f64::from(u32::try_from(tracks).unwrap()) * (wide + 8.0)
                    - 8.0;
                let head = numbers(&gacha["head"]);
                assert!(
                    near(head[0], cells[0][0].as_f64().unwrap()) && near(head[1], column_end),
                    "{look}: the head of a gacha is not over its columns: {at}"
                );
            }
            let (form, pictures) = (numbers(&at["side"]), numbers(&at["pictures"]));
            if width >= 1024 {
                assert!(
                    pictures[0] >= form[0] + 400.0 + 24.0 - 1.0 && near(pictures[1], form[1]),
                    "{look}: the pictures are not beside the form: {at}"
                );
            } else {
                assert!(
                    pictures[1] >= form[3],
                    "{look}: the pictures are not below the form: {at}"
                );
            }
        }
    }
}

/// Where the finished pictures lie against the pictures and the first gacha, and how wide
/// their strip is against what it shows.
const FINALS_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const list = document.querySelector('[data-region=finals] .cells');
const cells = [...list.querySelectorAll('[data-cell]')].map((cell) => {
  const at = box(cell);
  return [at.left, at.top, at.width, at.height];
});
return {
  pageWidth: document.documentElement.scrollWidth,
  cells,
  list: [list.scrollWidth, list.clientWidth, box(list).bottom],
  pictures: box(document.querySelector('.pictures')).left,
  gacha: box(document.querySelector('[data-gacha]')).top,
};";

async fn finals_in_the_windows(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (768, 1024), (375, 812), (320, 640)] {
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
            // the last asked for first: the squares, then the landscape picture
            for (at_, cell) in cells.iter().enumerate() {
                let wide = if at_ < DRAWN {
                    128.0
                } else {
                    128.0 * f64::from(WIDE.0) / f64::from(WIDE.1)
                };
                let cell = numbers(cell);
                assert!(
                    near(cell[1], numbers(&cells[0])[1])
                        && near(cell[2], wide)
                        && near(cell[3], 128.0),
                    "{look}: the strip is not one row 128px high of the shapes of the pictures: {at}"
                );
            }
            let list = numbers(&at["list"]);
            assert!(
                list[2] < at["gacha"].as_f64().unwrap()
                    && near(numbers(&cells[0])[0], at["pictures"].as_f64().unwrap()),
                "{look}: the strip is not at the head of the pictures: {at}"
            );
            if width < 768 {
                assert!(
                    list[0] > list[1],
                    "{look}: the strip does not run on sideways within itself: {at}"
                );
            }
        }
    }
    // the keys bring a cell the strip shows in part into it whole, with its ring
    page.look("dark", 375, 812).await;
    open(&page, &server).await;
    page.js(
        "document.querySelector('[data-region=finals] [data-cell]').focus();",
        Value::Null,
    )
    .await;
    page.keys(&["l", "l"]).await;
    let at = page
        .js(
            "const list = document.querySelector('[data-region=finals] .cells'); \
             const shown = list.getBoundingClientRect(); \
             const cell = document.activeElement.getBoundingClientRect(); \
             return {scrolled: list.scrollLeft, ring: [cell.left - 4 - shown.left, shown.right - cell.right - 4]};",
            Value::Null,
        )
        .await;
    let ring = numbers(&at["ring"]);
    assert!(
        at["scrolled"].as_f64().unwrap() > 0.0 && ring[0] >= -0.5 && ring[1] >= -0.5,
        "the cell the keys are on is not whole in the strip: {at}"
    );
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

/// The keys of `WebDriver` for the keys that are no characters.
const DOWN: &str = "\u{E015}";
const ENTER: &str = "\u{E007}";
const ESCAPE: &str = "\u{E00C}";
const TAB: &str = "\u{E004}";
const SHIFT: &str = "\u{E008}";

async fn keys_in_the_grid(page: Arc<Page>, server: Arc<Server>) {
    // six columns beside the form, three in a narrow window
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
        page.keys(&["k"]).await;
        let at = page.js(FOCUS_JS, Value::Null).await;
        assert_eq!(
            (&at["region"], &at["focused"]),
            (&json!("finals"), &json!(1)),
            "{look}: up from the first row is not into the strip: {at}"
        );
        page.keys(&["j"]).await;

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
}

/// Where what holds the keys lies against the header and the bottom of the window.
const CLEAR_JS: &str = "
const active = document.activeElement;
if (active === document.body) return {left: true};
const at = active.getBoundingClientRect();
const header = document.querySelector('header');
const below = active.closest('header') ? 0 : header.getBoundingClientRect().bottom;
return {
  what: active.tagName + ' ' + (active.getAttribute('aria-label') ?? active.textContent.trim().slice(0, 20)),
  clear: [at.top - below, innerHeight - at.bottom],
};";

async fn focus_clear_of_the_header(page: Arc<Page>, server: Arc<Server>) {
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
const whole = [...document.querySelectorAll('[role=dialog] button')].find((b) => b.textContent.trim() === '原寸');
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
        open(&page, &server).await;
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

        click(&page, "[role=dialog] button", "原寸").await;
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

/// Where the column of the settings and its sections lie, and how wide the page is.
const SETTINGS_JS: &str = "
const box = (element) => element.getBoundingClientRect();
const column = box(document.querySelector('div.settings'));
const sections = [...document.querySelectorAll('div.settings section')].map((part) => {
  const at = box(part);
  return [at.left, at.right];
});
return {
  pageWidth: document.documentElement.scrollWidth,
  column: [column.left, innerWidth - column.right, column.width],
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
                    near(section[0], column[0]) && near(section[1], f64::from(width) - column[1]),
                    "{look}: a section does not span the column: {at}"
                );
            }
        }
    }
    // from the gachas by the menu, and back by the browser's Back
    page.look("dark", 1280, 720).await;
    open(&page, &server).await;
    page.js(
        "document.querySelector('header .icon-btn').click();",
        Value::Null,
    )
    .await;
    click(&page, "nav.menu button", "設定").await;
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
            "\u{E007}".to_owned()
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
            page.keys(&["\u{E004}"]).await;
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
        page.keys(&["\u{E00C}", "\u{E00C}"]).await;
    }
}

async fn draw_button_in_a_low_window(page: Arc<Page>, server: Arc<Server>) {
    page.look("light", 1280, 720).await;
    open(&page, &server).await;
    let at = page
        .js(
            "const draw = document.querySelector('form button[type=submit]').getBoundingClientRect(); \
             return [draw.top, draw.bottom, innerHeight, scrollY];",
            Value::Null,
        )
        .await;
    let at = numbers(&at);
    assert!(
        at[3] == 0.0 && at[0] >= 0.0 && at[1] <= at[2],
        "the draw button is out of the window: {at:?}"
    );

    // the edits too: what asks for an edit, and keeps it as a template, under the form
    page.js(
        "document.querySelector('a[href=\"/edit\"]').click();",
        Value::Null,
    )
    .await;
    let at = page
        .until(
            "the edits are shown",
            "const form = document.querySelector('form.edit-form'); \
             if (!form) return null; \
             const ask = form.querySelector('button[type=submit]').getBoundingClientRect(); \
             const keep = form.querySelector('[data-keep-template]').getBoundingClientRect(); \
             return [ask.top, ask.bottom, keep.bottom, innerHeight, scrollY];",
            Value::Null,
        )
        .await;
    let at = numbers(&at);
    assert!(
        at[4] == 0.0 && at[0] >= 0.0 && at[1] <= at[3] && at[2] <= at[3],
        "what asks for an edit is out of the window: {at:?}"
    );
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
  sent: 'form.edit-form section.sent' };
const header = document.querySelector('header').getBoundingClientRect().bottom;
const wrong = [];
for (const [name, selector] of Object.entries(fields)) {
  const field = document.querySelector(selector);
  if (!field) return null;
  const box = field.getBoundingClientRect();
  let [top, bottom, left, right] = [Math.max(box.top, header), Math.min(box.bottom, innerHeight),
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
    page.look("light", 1280, 720).await;
    page.open(&server.url("/edit")).await;
    let fill = "form.edit-form [data-fill]";
    page.until(
        "the edit's form",
        "return !!document.querySelector('form.edit-form details.also');",
        Value::Null,
    )
    .await;
    cues_shown(&page, fill, [0, 0], "all the fields seen: no cue").await;
    // the edit as it mostly is: one picture in, its instruction written, nothing open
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
    cues_shown(&page, fill, [0, 0], "one picture in: no cue").await;
    let whole = page
        .settled(
            "const fill = document.querySelector('form.edit-form [data-fill]'); \
             return [fill.scrollHeight, fill.clientHeight];",
            Value::Null,
        )
        .await;
    let whole = numbers(&whole);
    assert!(
        whole[0] <= whole[1],
        "one picture in, the fields do not all fit in a window of 1280 by 720: {whole:?}"
    );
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
             const header = document.querySelector('header').getBoundingClientRect(); \
             return [box.top, box.bottom, header.bottom, innerHeight, \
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
    open(&page, &server).await;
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
        open(&page, &server).await;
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

/// What lies under the panel of the words: the cells and the buttons of the pictures whose
/// boxes meet it.
const UNDER_JS: &str = "
const panel = document.querySelector('.tag-browser')?.getBoundingClientRect();
if (!panel || panel.width === 0) return null;
const meets = (box) => box.width > 0 && box.left < panel.right && box.right > panel.left
  && box.top < panel.bottom && box.bottom > panel.top;
// what is seen of an element: its box, within what of it a list that scrolls shows
const seen = (element) => {
  let box = element.getBoundingClientRect();
  for (let up = element.parentElement; up; up = up.parentElement) {
    if (getComputedStyle(up).overflowX !== 'visible') {
      const clip = up.getBoundingClientRect();
      box = new DOMRect(Math.max(box.left, clip.left), box.top,
        Math.max(0, Math.min(box.right, clip.right) - Math.max(box.left, clip.left)), box.height);
    }
  }
  return box;
};
const under = [...document.querySelectorAll('main [data-cell], main .pictures button')]
  .filter((element) => meets(seen(element)))
  .map((element) => element.getAttribute('aria-label') ?? element.dataset.id ?? element.tagName);
return { under, panel: [panel.left, panel.top, panel.right, panel.bottom],
  pageWidth: document.documentElement.scrollWidth };";

async fn nothing_under_the_panel(page: Arc<Page>, server: Arc<Server>) {
    for (width, height) in [(1280, 720), (1024, 768)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open(&page, &server).await;
        page.js("document.activeElement?.blur();", Value::Null)
            .await;
        page.chord(&[CONTROL, "/"]).await;
        let at = page
            .until(
                "the panel opens and the pictures move aside",
                &format!("const now = (() => {{ {UNDER_JS} }})(); return now && now.under.length === 0 ? now : (window.lastUnder = now, null);"),
                Value::Null,
            )
            .await;
        assert_eq!(at["pageWidth"], width, "{look}: the page widens: {at}");
        // the menu opens over it
        page.js(
            "document.querySelector('header .icon-btn').click();",
            Value::Null,
        )
        .await;
        let over = page
            .until(
                "the menu opens",
                "const item = document.querySelector('nav.menu button'); if (!item) return null; \
                 const box = item.getBoundingClientRect(); \
                 const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2); \
                 return [item.contains(top) || top === item];",
                Value::Null,
            )
            .await;
        assert_eq!(over, json!([true]), "{look}: the menu is under the panel");
        page.keys(&["\u{E00C}"]).await;
    }

    // at the bottom of a narrow window: the end of the page, and a cell the keys are on, above it
    page.look("light", 375, 812).await;
    open(&page, &server).await;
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
             return [last.bottom, sheet.top];",
            Value::Null,
        )
        .await;
    let end = numbers(&end);
    assert!(
        end[0] <= end[1],
        "the end of the page stays under the panel: {end:?}"
    );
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
    page.keys(&["\u{E00C}"]).await;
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
    page.keys(&["\u{E007}"]).await;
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

/// Where the draw button and the box of the text sent are, in the page.
const PLACES_JS: &str = "
const top = (element) => element.getBoundingClientRect().top + scrollY;
const sent = document.querySelector('section[aria-label=送る文]');
const toggle = sent.querySelector('button');
return {
  draw: top(document.querySelector('form button[type=submit]')),
  sent: sent.getBoundingClientRect().height,
  line: sent.querySelector('[data-prompt=positive]')?.textContent.trim() ?? '',
  family: sent.dataset.family ?? null,
  toggle: toggle !== null && !toggle.disabled && toggle.tabIndex >= 0,
};";

async fn sent_text_in_its_place(page: Arc<Page>, server: Arc<Server>) {
    let long = "a lighthouse on a cliff, waves, sunset, cloud, seashell, sea foam, a quiet \
        harbour at dusk, gulls over the water, (sea breeze:1.2), a small boat, lamps along the \
        pier, a long shadow on the sand";
    for (width, height) in [(1280, 720), (375, 812)] {
        let look = format!("{width}x{height}");
        page.look("light", width, height).await;
        open(&page, &server).await;
        let empty = page.js(PLACES_JS, Value::Null).await;
        assert_eq!(
            empty["line"], "",
            "{look}: something is sent before writing"
        );
        assert_eq!(
            empty["toggle"], true,
            "{look}: the button of the whole is no stop of Tab: {empty}"
        );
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
                "the text sent is shown",
                &format!("const now = (() => {{ {PLACES_JS} }})(); return now.line.startsWith('a lighthouse') ? now : null;"),
                Value::Null,
            )
            .await;
        for (key, what) in [("draw", "the draw button"), ("sent", "the box")] {
            let (was, is) = (empty[key].as_f64().unwrap(), written[key].as_f64().unwrap());
            assert!(
                (was - is).abs() < 0.5,
                "{look}: {what} moves with what is written: {empty} {written}"
            );
        }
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
                "the text sent for the other model is shown",
                &format!(
                    "const now = (() => {{ {PLACES_JS} }})(); \
                     return document.querySelector('select').value === 'anima-aesthetic-v1.1' \
                        && now.line !== '' ? now : null;"
                ),
                Value::Null,
            )
            .await;
        assert!(
            (empty["draw"].as_f64().unwrap() - other["draw"].as_f64().unwrap()).abs() < 0.5,
            "{look}: the draw button moves with the model: {empty} {other}"
        );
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
        "the gacha drawn is brought into view below the header",
        "const gachas = document.querySelectorAll('[data-gacha]'); \
         if (gachas.length !== 3) return false; \
         const at = gachas[0].getBoundingClientRect(); \
         const header = document.querySelector('header').getBoundingClientRect(); \
         return at.top >= header.bottom && at.top < innerHeight / 2 \
             && document.activeElement === gachas[0].querySelector('[data-cell]');",
        Value::Null,
    )
    .await;
    // what it asked for is called off again: nothing else is drawn
    let gachas = until(&server, "/api/gachas", |_| true).await;
    let id = &gachas["gachas"][0]["id"];
    reqwest::Client::new()
        .post(server.url(&format!("/api/gachas/{id}/cancel")))
        .send()
        .await
        .unwrap();
}

const CONTROL: &str = "\u{E009}";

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
