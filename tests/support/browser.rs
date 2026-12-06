//! A real browser for the page tests: `chrome-headless-shell` of Chrome for Testing, driven
//! directly over the Chrome `DevTools` Protocol (`CDP`) WebSocket.
//!
//! One browser process (or an already running one named by `CHROME_CDP_URL`) is shared across
//! tests; each test gets its own isolated `BrowserContext` via [`Browser::new_page`] so tests
//! can run in parallel without sharing cookies, storage, viewport size, color-scheme media,
//! or injected scripts. `bin/browser` fetches the pinned `chrome-headless-shell` into the
//! user's cache.
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::File,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::{
    cdp::{
        KeySpec, chrome_args, editing_commands, key_spec, mouse_button, normalize_cdp_url,
        parse_ws_url, truthy, wrap_js,
    },
    server::PATIENCE,
};

/// A script that answers once the page has drawn two frames.
const FRAMES: &str = "return new Promise((done) => \
    requestAnimationFrame(() => requestAnimationFrame(() => done(true))));";
/// How often polling checks again.
const AGAIN: Duration = Duration::from_millis(10);
/// How long browser startup waits for `DevTools` to print its WebSocket URL.
const START_PATIENCE: Duration = Duration::from_secs(15);
/// How long a single CDP command waits for a response.
const COMMAND_PATIENCE: Duration = Duration::from_secs(30);
/// How long [`Page::open`] waits for `Page.loadEventFired`.
const NAVIGATE_PATIENCE: Duration = Duration::from_secs(15);
/// Optional environment variable pointing to an existing CDP WebSocket endpoint (`ws://...`).
const CDP_URL_ENV: &str = "CHROME_CDP_URL";

/// Where `bin/browser` keeps `chrome-headless-shell`, fetching it when not cached yet.
fn fetched() -> PathBuf {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/bin/browser");
    let ran = Command::new("python3")
        .arg("-B")
        .arg(script)
        .stderr(Stdio::inherit())
        .output()
        .unwrap_or_else(|error| panic!("{script} could not be run: {error}"));
    assert!(
        ran.status.success(),
        "{script} did not fetch the browser ({})",
        ran.status
    );
    PathBuf::from(
        String::from_utf8(ran.stdout)
            .expect("bin/browser prints a UTF-8 path")
            .trim(),
    )
}

/// Lock helper that recovers the inner value if another task panicked while holding it.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A managed `chrome-headless-shell` child process and its temporary profile directory.
struct OwnedProcess {
    child: Child,
    ended: bool,
    /// Temporary profile and stderr log directory; removed after `end()` on drop.
    _scratch: tempfile::TempDir,
}

impl OwnedProcess {
    fn end(&mut self) {
        if self.ended {
            return;
        }
        let group = format!("-{}", self.child.id());
        let _ = Command::new("kill")
            .args(["-TERM", "--", &group])
            .stderr(Stdio::null())
            .status();
        let _ = self.child.wait();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Command::new("kill")
            .args(["-0", "--", &group])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
            && Instant::now() < deadline
        {
            std::thread::sleep(AGAIN);
        }
        let _ = Command::new("kill")
            .args(["-KILL", "--", &group])
            .stderr(Stdio::null())
            .status();
        self.ended = true;
    }
}

impl Drop for OwnedProcess {
    fn drop(&mut self) {
        self.end();
    }
}

type PendingMap = HashMap<u64, oneshot::Sender<Result<Value, String>>>;
type LoadMap = HashMap<String, watch::Sender<u64>>;

/// Multiplexed CDP WebSocket connection shared across all [`Page`] instances of a [`Browser`].
struct Cdp {
    tx: mpsc::UnboundedSender<String>,
    next_id: AtomicU64,
    pending: Arc<Mutex<PendingMap>>,
    loads: Arc<Mutex<LoadMap>>,
    task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Cdp {
    async fn connect(ws_url: &str) -> Arc<Self> {
        let (ws, _) = connect_async(ws_url)
            .await
            .unwrap_or_else(|error| panic!("could not connect to CDP at {ws_url}: {error}"));
        let (mut write, mut read) = ws.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let pending = Arc::new(Mutex::new(PendingMap::new()));
        let loads = Arc::new(Mutex::new(LoadMap::new()));

        let pending_task = Arc::clone(&pending);
        let loads_task = Arc::clone(&loads);
        let handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    outgoing = rx.recv() => {
                        let Some(text) = outgoing else {
                            let _ = write.send(Message::Close(None)).await;
                            break;
                        };
                        if write.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                    incoming = read.next() => {
                        let Some(Ok(message)) = incoming else {
                            break;
                        };
                        match message {
                            Message::Text(text) => {
                                Self::dispatch(&text, &pending_task, &loads_task);
                            }
                            Message::Ping(payload) => {
                                if write.send(Message::Pong(payload)).await.is_err() {
                                    break;
                                }
                            }
                            Message::Close(_) => break,
                            Message::Binary(_) | Message::Pong(_) | Message::Frame(_) => {}
                        }
                    }
                }
            }
            for (_, waiter) in lock(&pending_task).drain() {
                let _ = waiter.send(Err("CDP connection closed".to_owned()));
            }
        });

        Arc::new(Self {
            tx,
            next_id: AtomicU64::new(1),
            pending,
            loads,
            task: Mutex::new(Some(handle)),
        })
    }

    fn dispatch(text: &str, pending: &Mutex<PendingMap>, loads: &Mutex<LoadMap>) {
        let Ok(msg) = serde_json::from_str::<Value>(text) else {
            return;
        };
        if let Some(id) = msg.get("id").and_then(Value::as_u64) {
            if let Some(waiter) = lock(pending).remove(&id) {
                let outcome = msg.get("error").map_or_else(
                    || Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                    |error| Err(error.to_string()),
                );
                let _ = waiter.send(outcome);
            }
            return;
        }
        if msg.get("method").and_then(Value::as_str) == Some("Page.loadEventFired")
            && let Some(session_id) = msg.get("sessionId").and_then(Value::as_str)
            && let Some(sender) = lock(loads).get(session_id)
        {
            sender.send_modify(|count| *count += 1);
        }
    }

    fn register_session(&self, session_id: &str) -> watch::Receiver<u64> {
        let (tx, rx) = watch::channel(0u64);
        lock(&self.loads).insert(session_id.to_owned(), tx);
        rx
    }

    fn unregister_session(&self, session_id: &str) {
        lock(&self.loads).remove(session_id);
    }

    async fn call(
        &self,
        session_id: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut payload = json!({"id": id, "method": method, "params": params});
        if let Some(session) = session_id {
            payload["sessionId"] = Value::String(session.to_owned());
        }
        let encoded = serde_json::to_string(&payload).map_err(|error| error.to_string())?;
        let (waiter, answer) = oneshot::channel();
        lock(&self.pending).insert(id, waiter);
        if self.tx.send(encoded).is_err() {
            lock(&self.pending).remove(&id);
            return Err("CDP connection closed".to_owned());
        }
        match tokio::time::timeout(COMMAND_PATIENCE, answer).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) => Err("CDP response channel closed".to_owned()),
            Err(_) => {
                lock(&self.pending).remove(&id);
                Err(format!("{method} timed out after {COMMAND_PATIENCE:?}"))
            }
        }
    }

    async fn shutdown(&self) {
        let handle = lock(&self.task).take();
        if let Some(handle) = handle {
            handle.abort();
            let _ = handle.await;
        }
    }
}

/// One `chrome-headless-shell` browser shared by every test in a run.
pub struct Browser {
    cdp: Arc<Cdp>,
    owned: Option<OwnedProcess>,
}

impl Browser {
    /// Connects to `CHROME_CDP_URL` when set, otherwise starts one `chrome-headless-shell`
    /// process pinned by `bin/browser`.
    pub async fn start() -> Self {
        let external = std::env::var(CDP_URL_ENV).ok();
        if let Some(ws_url) =
            normalize_cdp_url(external.as_deref()).unwrap_or_else(|message| panic!("{message}"))
        {
            let cdp = Cdp::connect(&ws_url).await;
            return Self { cdp, owned: None };
        }

        let place = fetched();
        let binary = place.join("chrome-headless-shell-linux64/chrome-headless-shell");
        let scratch = tempfile::tempdir().expect("create temporary browser profile directory");
        let profile = scratch.path().join("profile");
        let log_path = scratch.path().join("chrome.log");
        let log_file = File::create(&log_path).expect("create browser stderr log");

        let mut command = Command::new(&binary);
        crate::server::ends_with_its_starter(&mut command);
        let mut child = command
            .args(chrome_args(&profile))
            .stdout(Stdio::null())
            .stderr(Stdio::from(log_file))
            // its own group, so that every renderer and helper process ends with it
            .process_group(0)
            .spawn()
            .unwrap_or_else(|error| panic!("could not start {}: {error}", binary.display()));

        let deadline = Instant::now() + START_PATIENCE;
        let ws_url = loop {
            let log = std::fs::read_to_string(&log_path).unwrap_or_default();
            if let Some(url) = parse_ws_url(&log) {
                break url;
            }
            if let Some(status) = child.try_wait().expect("poll chrome-headless-shell status") {
                panic!("chrome-headless-shell exited early ({status}):\n{log}");
            }
            assert!(
                Instant::now() < deadline,
                "chrome-headless-shell did not print a DevTools URL within {START_PATIENCE:?}:\n{log}"
            );
            tokio::time::sleep(AGAIN).await;
        };

        let owned = OwnedProcess {
            child,
            ended: false,
            _scratch: scratch,
        };
        let cdp = Cdp::connect(&ws_url).await;
        Self {
            cdp,
            owned: Some(owned),
        }
    }

    /// Opens an isolated `BrowserContext` and page inside this browser.
    pub async fn new_page(&self) -> Page {
        let created_ctx = self
            .cdp
            .call(
                None,
                "Target.createBrowserContext",
                json!({"disposeOnDetach": true}),
            )
            .await
            .unwrap_or_else(|error| panic!("Target.createBrowserContext failed: {error}"));
        let context_id = created_ctx["browserContextId"]
            .as_str()
            .expect("browserContextId is a string")
            .to_owned();

        let created_target = self
            .cdp
            .call(
                None,
                "Target.createTarget",
                json!({
                    "url": "about:blank",
                    "browserContextId": context_id,
                    "width": 1280,
                    "height": 800,
                }),
            )
            .await
            .unwrap_or_else(|error| panic!("Target.createTarget failed: {error}"));
        let target_id = created_target["targetId"]
            .as_str()
            .expect("targetId is a string")
            .to_owned();

        let attached = self
            .cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": target_id, "flatten": true}),
            )
            .await
            .unwrap_or_else(|error| panic!("Target.attachToTarget failed: {error}"));
        let session_id = attached["sessionId"]
            .as_str()
            .expect("sessionId is a string")
            .to_owned();

        let loads = self.cdp.register_session(&session_id);
        let page = Page {
            cdp: Arc::clone(&self.cdp),
            context_id,
            session_id,
            loads,
            pointer_pos: Mutex::new((0.0, 0.0)),
            closed: AtomicBool::new(false),
        };
        page.cdp("Page.enable", json!({})).await;
        page
    }

    /// Closes the CDP connection, and stops the browser if this runner started it.
    pub async fn close(mut self) {
        if let Some(mut owned) = self.owned.take() {
            let _ = self.cdp.call(None, "Browser.close", json!({})).await;
            self.cdp.shutdown().await;
            owned.end();
        } else {
            self.cdp.shutdown().await;
        }
    }
}

/// One isolated page inside its own `BrowserContext`, safe to run concurrently with sibling pages.
pub struct Page {
    cdp: Arc<Cdp>,
    context_id: String,
    session_id: String,
    loads: watch::Receiver<u64>,
    pointer_pos: Mutex<(f64, f64)>,
    closed: AtomicBool,
}

impl Page {
    /// Sends a CDP command to this page's session and returns its result.
    async fn cdp(&self, command: &str, params: Value) -> Value {
        self.cdp
            .call(Some(&self.session_id), command, params)
            .await
            .unwrap_or_else(|error| panic!("{command} failed: {error}"))
    }

    /// Disposes this page's `BrowserContext` so its storage and renderer are freed promptly.
    pub async fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.cdp.unregister_session(&self.session_id);
        let _ = self
            .cdp
            .call(
                None,
                "Target.disposeBrowserContext",
                json!({"browserContextId": self.context_id}),
            )
            .await;
    }

    /// Opens `url`, and returns once the browser has fired the document's `load` event.
    pub async fn open(&self, url: &str) {
        let mut loads = self.loads.clone();
        let before = *loads.borrow_and_update();
        let result = self.cdp("Page.navigate", json!({"url": url})).await;
        if let Some(error) = result.get("errorText").and_then(Value::as_str) {
            panic!("could not open {url}: {error}");
        }
        if result.get("loaderId").is_some() {
            let waited =
                tokio::time::timeout(NAVIGATE_PATIENCE, loads.wait_for(|&count| count > before))
                    .await;
            assert!(
                matches!(waited, Ok(Ok(_))),
                "page did not finish loading {url} within {NAVIGATE_PATIENCE:?}"
            );
        }
    }

    /// Goes back a step in the history of the browser, as its Back button does.
    pub async fn back(&self) {
        let history = self.cdp("Page.getNavigationHistory", json!({})).await;
        let current = history["currentIndex"]
            .as_u64()
            .and_then(|index| usize::try_from(index).ok())
            .expect("navigation history has currentIndex");
        assert!(current > 0, "cannot navigate back from history index 0");
        let entry_id = history["entries"][current - 1]["id"]
            .as_i64()
            .expect("previous history entry has id");
        self.cdp("Page.navigateToHistoryEntry", json!({"entryId": entry_id}))
            .await;
    }

    /// Runs `script` as the body of an async function on the page with `args` bound to
    /// `arguments`, and returns its resolved JSON value.
    pub async fn js(&self, script: &str, args: Value) -> Value {
        let expression = wrap_js(script, &args);
        let result = self
            .cdp(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "awaitPromise": true,
                    "returnByValue": true,
                }),
            )
            .await;
        if let Some(details) = result.get("exceptionDetails") {
            let message = details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .map_or_else(|| details.to_string(), str::to_owned);
            panic!("the page could not run `{script}`: {message}");
        }
        result["result"]
            .get("value")
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Runs `script` as [`Page::js`] does until it answers the same twice, two frames of the
    /// page apart: what the page lays out again in answer to how it was laid out (as a
    /// `ResizeObserver` tells it, a frame later) has settled. After [`PATIENCE`] the test fails
    /// with the last two answers.
    pub async fn settled(&self, script: &str, args: Value) -> Value {
        let deadline = Instant::now() + PATIENCE;
        let mut last = self.js(script, args.clone()).await;
        loop {
            self.js(FRAMES, Value::Null).await;
            let now = self.js(script, args.clone()).await;
            if now == last {
                return now;
            }
            assert!(
                Instant::now() < deadline,
                "the page did not settle: {last}, then {now}"
            );
            last = now;
        }
    }

    /// Runs `script` (as [`Page::js`] does) every 10ms until it returns what JavaScript takes
    /// for true, and answers with that. After [`PATIENCE`] the test fails, saying `what` was
    /// waited for and what came back last.
    pub async fn until(&self, what: &str, script: &str, args: Value) -> Value {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let value = self.js(script, args.clone()).await;
            if truthy(&value) {
                return value;
            }
            assert!(
                Instant::now() < deadline,
                "{what}: not so after {PATIENCE:?} (last: {value})"
            );
            tokio::time::sleep(AGAIN).await;
        }
    }

    /// Dispatches a keyDown / rawKeyDown event for `spec` with `modifiers` active.
    async fn dispatch_key_down(&self, spec: &KeySpec, modifiers: u32) {
        let non_shift_mod = modifiers & !8;
        let commands = editing_commands(modifiers, &spec.key);
        let mut params = if let Some(text) = spec.text.as_deref().filter(|_| non_shift_mod == 0) {
            json!({
                "type": "keyDown",
                "key": spec.key,
                "code": spec.code,
                "windowsVirtualKeyCode": spec.virtual_key_code,
                "nativeVirtualKeyCode": spec.virtual_key_code,
                "modifiers": modifiers,
                "text": text,
                "unmodifiedText": text,
            })
        } else {
            json!({
                "type": "rawKeyDown",
                "key": spec.key,
                "code": spec.code,
                "windowsVirtualKeyCode": spec.virtual_key_code,
                "nativeVirtualKeyCode": spec.virtual_key_code,
                "modifiers": modifiers,
            })
        };
        if !commands.is_empty() {
            params["commands"] = json!(commands);
        }
        self.cdp("Input.dispatchKeyEvent", params).await;
    }

    /// Dispatches a keyUp event for `spec` with `modifiers` active.
    async fn dispatch_key_up(&self, spec: &KeySpec, modifiers: u32) {
        self.cdp(
            "Input.dispatchKeyEvent",
            json!({
                "type": "keyUp",
                "key": spec.key,
                "code": spec.code,
                "windowsVirtualKeyCode": spec.virtual_key_code,
                "nativeVirtualKeyCode": spec.virtual_key_code,
                "modifiers": modifiers,
            }),
        )
        .await;
    }

    /// Presses and lets go of each of `keys` in turn, as a keyboard would, on what holds the
    /// focus: a key is a character or a standard DOM key name (`ArrowDown`, `Enter`, `Escape`,
    /// `Tab`, etc.).
    pub async fn keys(&self, keys: &[&str]) {
        for key in keys {
            let spec = key_spec(key).unwrap_or_else(|| panic!("unsupported key {key:?}"));
            self.dispatch_key_down(&spec, spec.modifier_bit).await;
            self.dispatch_key_up(&spec, 0).await;
        }
    }

    /// Runs `script` first on every page opened from now, until [`Page::forget`] is told what
    /// this answers.
    pub async fn before_each_page(&self, script: &str) -> Value {
        self.cdp(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({"source": script}),
        )
        .await["identifier"]
            .clone()
    }

    /// Runs the script `identifier` names on no page opened from now.
    pub async fn forget(&self, identifier: Value) {
        self.cdp(
            "Page.removeScriptToEvaluateOnNewDocument",
            json!({"identifier": identifier}),
        )
        .await;
    }

    /// Moves and presses the mouse as `actions` say (`pointerMove`, `pointerDown`, `pointerUp`
    /// with `x` and `y` in the window and `button` 0 left / 1 middle / 2 right).
    pub async fn pointer(&self, actions: &[Value]) {
        let (mut x, mut y) = *lock(&self.pointer_pos);
        let mut buttons: u32 = 0;
        for action in actions {
            let kind = action["type"]
                .as_str()
                .expect("pointer action has string type");
            match kind {
                "pointerMove" => {
                    x = action["x"].as_f64().expect("pointerMove has numeric x");
                    y = action["y"].as_f64().expect("pointerMove has numeric y");
                    self.cdp(
                        "Input.dispatchMouseEvent",
                        json!({
                            "type": "mouseMoved",
                            "x": x,
                            "y": y,
                            "buttons": buttons,
                        }),
                    )
                    .await;
                }
                "pointerDown" => {
                    let index = action["button"]
                        .as_u64()
                        .expect("pointerDown has numeric button");
                    let (button, bit) = mouse_button(index)
                        .unwrap_or_else(|| panic!("unsupported mouse button {index}"));
                    buttons |= bit;
                    self.cdp(
                        "Input.dispatchMouseEvent",
                        json!({
                            "type": "mousePressed",
                            "x": x,
                            "y": y,
                            "button": button,
                            "buttons": buttons,
                            "clickCount": 1,
                        }),
                    )
                    .await;
                }
                "pointerUp" => {
                    let index = action["button"]
                        .as_u64()
                        .expect("pointerUp has numeric button");
                    let (button, bit) = mouse_button(index)
                        .unwrap_or_else(|| panic!("unsupported mouse button {index}"));
                    buttons &= !bit;
                    self.cdp(
                        "Input.dispatchMouseEvent",
                        json!({
                            "type": "mouseReleased",
                            "x": x,
                            "y": y,
                            "button": button,
                            "buttons": buttons,
                            "clickCount": 1,
                        }),
                    )
                    .await;
                }
                other => panic!("unsupported pointer action {other:?}"),
            }
        }
        *lock(&self.pointer_pos) = (x, y);
    }

    /// Presses `keys` down together, in turn, and lets them go the other way round: a key with
    /// those that change it (`Shift`, `Control`) before it.
    pub async fn chord(&self, keys: &[&str]) {
        let specs: Vec<KeySpec> = keys
            .iter()
            .map(|key| key_spec(key).unwrap_or_else(|| panic!("unsupported key {key:?}")))
            .collect();
        let mut modifiers = 0u32;
        for spec in &specs {
            modifiers |= spec.modifier_bit;
            self.dispatch_key_down(spec, modifiers).await;
        }
        for spec in specs.iter().rev() {
            modifiers &= !spec.modifier_bit;
            self.dispatch_key_up(spec, modifiers).await;
        }
    }

    /// Holds the key `key` (of `code`, and of `key_code` on Windows, typing `text`) down on
    /// what holds the focus, as a keyboard does: pressed, repeated `repeats` times 40ms apart,
    /// then let go.
    pub async fn hold(&self, (key, code, key_code, text): (&str, &str, u32, &str), repeats: usize) {
        let down = |repeat: bool| {
            json!({"type": "keyDown", "key": key, "code": code, "windowsVirtualKeyCode": key_code,
                "nativeVirtualKeyCode": key_code, "text": text, "unmodifiedText": text,
                "autoRepeat": repeat})
        };
        self.cdp("Input.dispatchKeyEvent", down(false)).await;
        for _ in 0..repeats {
            tokio::time::sleep(Duration::from_millis(40)).await;
            self.cdp("Input.dispatchKeyEvent", down(true)).await;
        }
        self.cdp(
            "Input.dispatchKeyEvent",
            json!({"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": key_code,
                "nativeVirtualKeyCode": key_code}),
        )
        .await;
    }

    /// Has the page shown in `theme` ("dark" or "light", as the system would prefer it) in a
    /// window `width` by `height`, and waits until the page has taken the size.
    pub async fn look(&self, theme: &str, width: u32, height: u32) {
        self.cdp(
            "Emulation.setEmulatedMedia",
            json!({"features": [{"name": "prefers-color-scheme", "value": theme}]}),
        )
        .await;
        self.cdp(
            "Emulation.setDeviceMetricsOverride",
            json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": false}),
        )
        .await;
        self.until(
            &format!("the window is {width} by {height} in the {theme}"),
            "const [width, height, theme] = arguments; \
             return innerWidth === width && innerHeight === height \
                 && matchMedia(`(prefers-color-scheme: ${theme})`).matches;",
            json!([width, height, theme]),
        )
        .await;
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        self.cdp.unregister_session(&self.session_id);
        let cdp = Arc::clone(&self.cdp);
        let context_id = self.context_id.clone();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let _ = cdp
                    .call(
                        None,
                        "Target.disposeBrowserContext",
                        json!({"browserContextId": context_id}),
                    )
                    .await;
            });
        }
    }
}
