//! Pure helpers for driving `chrome-headless-shell` over the Chrome `DevTools` Protocol.
use serde_json::{Value, json};
use std::path::Path;

const DEVTOOLS_PREFIX: &str = "DevTools listening on ";

/// Key metadata sent to CDP `Input.dispatchKeyEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeySpec {
    pub key: String,
    pub code: String,
    pub virtual_key_code: u32,
    pub text: Option<String>,
    pub modifier_bit: u32,
}

impl KeySpec {
    fn new(key: &str, code: &str, vk: u32, text: Option<&str>, modifier_bit: u32) -> Self {
        Self {
            key: key.to_owned(),
            code: code.to_owned(),
            virtual_key_code: vk,
            text: text.map(str::to_owned),
            modifier_bit,
        }
    }
}

/// Command-line flags for launching `chrome-headless-shell` on headless Linux.
///
/// Includes the proxy/keychain/GPU/shm flags required to prevent D-Bus and proxy hangs,
/// and omits `--single-process`.
pub fn chrome_args(profile_dir: &Path) -> Vec<String> {
    vec![
        "--remote-debugging-port=0".to_owned(),
        format!("--user-data-dir={}", profile_dir.display()),
        // without the scroll bars hidden a narrow window loses 15px to one
        "--window-size=1280,800".to_owned(),
        "--hide-scrollbars".to_owned(),
        "--no-first-run".to_owned(),
        "--no-default-browser-check".to_owned(),
        "--no-proxy-server".to_owned(),
        "--password-store=basic".to_owned(),
        "--use-mock-keychain".to_owned(),
        "--disable-gpu".to_owned(),
        "--disable-dev-shm-usage".to_owned(),
    ]
}

/// Extracts the `DevTools` WebSocket URL printed to stderr by `chrome-headless-shell`.
pub fn parse_ws_url(log: &str) -> Option<String> {
    log.lines().find_map(|line| {
        let rest = line.split_once(DEVTOOLS_PREFIX)?.1.trim();
        (rest.starts_with("ws://") || rest.starts_with("wss://")).then(|| rest.to_owned())
    })
}

/// Validates an optional `CHROME_CDP_URL` environment variable value.
pub fn normalize_cdp_url(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if value.starts_with("ws://") || value.starts_with("wss://") {
        Ok(Some(value.to_owned()))
    } else {
        Err(format!(
            "CHROME_CDP_URL must start with ws:// or wss:// (got {value:?})"
        ))
    }
}

/// Whether a JSON value is one JavaScript takes for true.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(yes) => *yes,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Wraps a script body and `arguments` array into an async IIFE for `Runtime.evaluate`.
pub fn wrap_js(script: &str, args: &Value) -> String {
    let normalized = match args {
        Value::Array(_) => args.clone(),
        Value::Null => json!([]),
        one => json!([one]),
    };
    let serialized = serde_json::to_string(&normalized).unwrap_or_else(|_| "[]".to_owned());
    format!("(async function() {{\n{script}\n}}).apply(null, {serialized})")
}

/// Maps a DOM key name or single ASCII character to its CDP `Input.dispatchKeyEvent` spec.
pub fn key_spec(key: &str) -> Option<KeySpec> {
    let named = match key {
        "ArrowLeft" => Some(KeySpec::new("ArrowLeft", "ArrowLeft", 37, None, 0)),
        "ArrowUp" => Some(KeySpec::new("ArrowUp", "ArrowUp", 38, None, 0)),
        "ArrowRight" => Some(KeySpec::new("ArrowRight", "ArrowRight", 39, None, 0)),
        "ArrowDown" => Some(KeySpec::new("ArrowDown", "ArrowDown", 40, None, 0)),
        "Enter" => Some(KeySpec::new("Enter", "Enter", 13, Some("\r"), 0)),
        "Escape" => Some(KeySpec::new("Escape", "Escape", 27, None, 0)),
        "Tab" => Some(KeySpec::new("Tab", "Tab", 9, None, 0)),
        "Backspace" => Some(KeySpec::new("Backspace", "Backspace", 8, None, 0)),
        "Alt" => Some(KeySpec::new("Alt", "AltLeft", 18, None, 1)),
        "Control" => Some(KeySpec::new("Control", "ControlLeft", 17, None, 2)),
        "Meta" => Some(KeySpec::new("Meta", "MetaLeft", 91, None, 4)),
        "Shift" => Some(KeySpec::new("Shift", "ShiftLeft", 16, None, 8)),
        " " => Some(KeySpec::new(" ", "Space", 32, Some(" "), 0)),
        "," => Some(KeySpec::new(",", "Comma", 188, Some(","), 0)),
        "." => Some(KeySpec::new(".", "Period", 190, Some("."), 0)),
        "/" => Some(KeySpec::new("/", "Slash", 191, Some("/"), 0)),
        "-" => Some(KeySpec::new("-", "Minus", 189, Some("-"), 0)),
        "_" => Some(KeySpec::new("_", "Minus", 189, Some("_"), 0)),
        ":" => Some(KeySpec::new(":", "Semicolon", 186, Some(":"), 0)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let mut chars = key.chars();
    let (Some(ch), None) = (chars.next(), chars.next()) else {
        return None;
    };
    if ch.is_ascii_alphabetic() {
        let upper = ch.to_ascii_uppercase();
        return Some(KeySpec::new(
            key,
            &format!("Key{upper}"),
            u32::from(upper as u8),
            Some(key),
            0,
        ));
    }
    if ch.is_ascii_digit() {
        return Some(KeySpec::new(
            key,
            &format!("Digit{ch}"),
            u32::from(ch as u8),
            Some(key),
            0,
        ));
    }
    None
}

/// Maps a W3C mouse button index (`0` left, `1` middle, `2` right) to CDP `(button, bit)`.
pub fn mouse_button(button: u64) -> Option<(&'static str, u32)> {
    match button {
        0 => Some(("left", 1)),
        1 => Some(("middle", 4)),
        2 => Some(("right", 2)),
        _ => None,
    }
}

/// Returns Chromium editing commands for a key chord when headless Linux requires them explicitly.
pub fn editing_commands(modifiers: u32, key: &str) -> &'static [&'static str] {
    match (modifiers, key) {
        (2, "z" | "Z") => &["undo"],
        _ => &[],
    }
}
