//! A real browser for the page tests: chrome-headless-shell of Chrome for Testing, driven
//! through the chromedriver of the same version over HTTP, by the commands of W3C
//! `WebDriver`, and by the commands of the Chrome `DevTools` Protocol chromedriver passes on
//! (`goog/cdp/execute`) for what `WebDriver` has no command for: the size and the theme of
//! the window.
//! `bin/browser` fetches both programs, of the version it pins, into the cache.
use serde_json::{Value, json};
use std::{
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use crate::server::PATIENCE;

/// A script that answers once the page has drawn two frames.
const FRAMES: &str = "return new Promise((done) => \
    requestAnimationFrame(() => requestAnimationFrame(() => done(true))));";
/// How often [`Page::until`] looks again.
const AGAIN: Duration = Duration::from_millis(10);

/// One browser with one page, for every test of a run, one test after another.
pub struct Page {
    driver: Child,
    /// The URL of the session, which the commands are sent under.
    session: String,
    http: reqwest::Client,
    /// Whether chromedriver and what it started have ended.
    ended: bool,
    /// The temporary directory chromedriver and the browser are started with (`TMPDIR`): the
    /// profile of the session lies in it, and goes with it once they have ended (a field is
    /// dropped after `drop`).
    _scratch: tempfile::TempDir,
}

/// Where `bin/browser` keeps the programs, which it fetches when they are not there yet.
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
    PathBuf::from(String::from_utf8(ran.stdout).unwrap().trim())
}

/// Whether a JSON value is one JavaScript takes for true.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(yes) => *yes,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

impl Page {
    /// Starts chromedriver, and a session with a browser.
    pub async fn start() -> Self {
        let place = fetched();
        let scratch = tempfile::tempdir().unwrap();
        let http = reqwest::Client::new();
        // chromedriver takes a port the system gives it, and tells which: a port found free
        // beforehand may be taken by another test's program by the time it is bound, which
        // would then answer in its place
        let mut driver = crate::server::ends_with_its_starter(&mut Command::new(
            place.join("chromedriver-linux64/chromedriver"),
        ))
        .arg("--port=0")
        .env("TMPDIR", scratch.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // its own group, so that what it started ends with it
        .process_group(0)
        .spawn()
        .unwrap();
        let port = Self::port_told(driver.stdout.take().unwrap());
        let base = format!("http://127.0.0.1:{port}");
        assert!(
            Self::answers(&http, &base, &mut driver).await,
            "chromedriver did not answer at {base}"
        );
        let mut page = Self {
            driver,
            session: String::new(),
            http,
            ended: false,
            _scratch: scratch,
        };
        let binary = place.join("chrome-headless-shell-linux64/chrome-headless-shell");
        let started = page
            .send(
                reqwest::Method::POST,
                &format!("{base}/session"),
                &json!({"capabilities": {"alwaysMatch": {
                    "browserName": "chrome",
                    "goog:chromeOptions": {
                        "binary": binary,
                        // without the scroll bars hidden a narrow window loses 15px to one
                        "args": ["--window-size=1280,800", "--hide-scrollbars"],
                    },
                }}}),
            )
            .await;
        let id = started["sessionId"].as_str().unwrap();
        page.session = format!("{base}/session/{id}");
        page
    }

    /// The port chromedriver says it took (`ChromeDriver was started successfully on port
    /// 42611.`), read from what it writes out, which is then read on to its end so that it is
    /// never held up writing more.
    fn port_told(out: std::process::ChildStdout) -> u16 {
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut known = false;
            for line in std::io::BufRead::lines(std::io::BufReader::new(out)).map_while(Result::ok)
            {
                if !known
                    && let Some(port) = line
                        .strip_prefix("ChromeDriver was started successfully on port ")
                        .and_then(|rest| rest.trim_end_matches('.').parse::<u16>().ok())
                {
                    let _ = tell.send(port);
                    known = true;
                }
            }
        });
        told.recv_timeout(PATIENCE)
            .expect("chromedriver did not tell the port it took")
    }

    /// Waits until chromedriver answers. `false` when it ended instead.
    async fn answers(http: &reqwest::Client, base: &str, driver: &mut Child) -> bool {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Ok(answer) = http.get(format!("{base}/status")).send().await {
                return answer.status().is_success();
            }
            if driver.try_wait().unwrap().is_some() {
                return false;
            }
            assert!(Instant::now() < deadline, "chromedriver did not answer");
            tokio::time::sleep(AGAIN).await;
        }
    }

    /// Ends the session and chromedriver, and waits until they are gone.
    pub async fn close(mut self) {
        let _ = self
            .http
            .delete(&self.session)
            .timeout(Duration::from_secs(10))
            .send()
            .await;
        self.end();
    }

    /// Ends chromedriver and what it started, and waits until it is gone.
    fn end(&mut self) {
        let group = format!("-{}", self.driver.id());
        let _ = Command::new("kill")
            .args(["-TERM", "--", &group])
            .stderr(Stdio::null())
            .status();
        let _ = self.driver.wait();
        // a browser that outlives chromedriver for a moment is in the same group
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

    /// Sends a command of `WebDriver` and answers with its value. A command that fails fails
    /// the test, with what the browser said.
    async fn send(&self, method: reqwest::Method, url: &str, body: &Value) -> Value {
        let mut request = self.http.request(method, url);
        if !body.is_null() {
            request = request.json(body);
        }
        let answer = request
            .send()
            .await
            .unwrap_or_else(|error| panic!("{url}: {error}"));
        let status = answer.status();
        let said: Value = answer.json().await.unwrap_or(Value::Null);
        assert!(status.is_success(), "{url}: {status} {said}");
        said["value"].clone()
    }

    /// Sends a command of the Chrome `DevTools` Protocol to the page.
    async fn cdp(&self, command: &str, params: Value) -> Value {
        let url = format!("{}/goog/cdp/execute", self.session);
        self.send(
            reqwest::Method::POST,
            &url,
            &json!({"cmd": command, "params": params}),
        )
        .await
    }

    /// Opens `url`, and returns once the browser has loaded it.
    pub async fn open(&self, url: &str) {
        let at = format!("{}/url", self.session);
        self.send(reqwest::Method::POST, &at, &json!({"url": url}))
            .await;
    }

    /// Goes back a step in the history of the browser, as its Back button does.
    pub async fn back(&self) {
        let url = format!("{}/back", self.session);
        self.send(reqwest::Method::POST, &url, &json!({})).await;
    }

    /// Runs `script` as the body of a function on the page, which is given `args` as
    /// `arguments`, and answers with what it returns (a promise is waited for).
    pub async fn js(&self, script: &str, args: Value) -> Value {
        let url = format!("{}/execute/sync", self.session);
        let args = match args {
            Value::Array(_) => args,
            Value::Null => json!([]),
            one => json!([one]),
        };
        let asked = json!({"script": script, "args": args});
        let answer = self
            .http
            .post(&url)
            .json(&asked)
            .send()
            .await
            .unwrap_or_else(|error| panic!("{url}: {error}"));
        let status = answer.status();
        let said: Value = answer.json().await.unwrap_or(Value::Null);
        assert!(
            status.is_success(),
            "the page could not run `{script}`: {}",
            said["value"]["message"]
                .as_str()
                .unwrap_or(&said.to_string())
        );
        said["value"].clone()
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

    /// Presses and lets go of each of `keys` in turn, as a keyboard would, on what holds the
    /// focus: a key is a character, or one of the codes of `WebDriver` for the keys that are
    /// none (`\u{E015}` for the arrow down).
    pub async fn keys(&self, keys: &[&str]) {
        let actions: Vec<Value> = keys
            .iter()
            .flat_map(|key| {
                [
                    json!({"type": "keyDown", "value": key}),
                    json!({"type": "keyUp", "value": key}),
                ]
            })
            .collect();
        let url = format!("{}/actions", self.session);
        self.send(
            reqwest::Method::POST,
            &url,
            &json!({"actions": [{"type": "key", "id": "keyboard", "actions": actions}]}),
        )
        .await;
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

    /// Moves and presses the mouse as `actions` say (the pointer actions of `WebDriver`, `x` and
    /// `y` in the window).
    pub async fn pointer(&self, actions: &[Value]) {
        let url = format!("{}/actions", self.session);
        self.send(
            reqwest::Method::POST,
            &url,
            &json!({"actions": [{
                "type": "pointer",
                "id": "mouse",
                "parameters": {"pointerType": "mouse"},
                "actions": actions,
            }]}),
        )
        .await;
    }

    /// Presses `keys` down together, in turn, and lets them go the other way round: a key with
    /// those that change it (Shift, Control) before it.
    pub async fn chord(&self, keys: &[&str]) {
        let mut actions: Vec<Value> = keys
            .iter()
            .map(|key| json!({"type": "keyDown", "value": key}))
            .collect();
        actions.extend(
            keys.iter()
                .rev()
                .map(|key| json!({"type": "keyUp", "value": key})),
        );
        let url = format!("{}/actions", self.session);
        self.send(
            reqwest::Method::POST,
            &url,
            &json!({"actions": [{"type": "key", "id": "keyboard", "actions": actions}]}),
        )
        .await;
    }

    /// Holds the key `key` (of `code`, and of `key_code` on Windows, typing `text`) down on
    /// what holds the focus, as a keyboard does: pressed, repeated `repeats` times 40ms apart,
    /// then let go. Through the Chrome `DevTools` Protocol, which tells a repeat as one: the
    /// actions of `WebDriver` do not.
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
        if !self.ended {
            self.end();
        }
    }
}
