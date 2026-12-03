//! Fetching a source of the dictionary, checked against its pin: it comes into a part beside
//! its place and takes its place once its size and SHA-256 match. A file already in its place
//! that matches is not fetched again, so that a fetch stopped or failed goes on from the
//! sources it has.
use image_desk_catalog::USER_AGENT;
use sha2::{Digest as _, Sha256};
use std::{
    io::{Read as _, Write as _},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use super::pins::Pin;

/// How often a fetch looks whether it is to stop while the publisher keeps silent.
const LOOK: Duration = Duration::from_millis(250);

/// What is said when a fetch was stopped.
pub const STOPPED: &str = "stopped";

/// The HTTP client of the fetches: no bound on how long a whole file takes, only on how long
/// the publisher may keep silent.
///
/// # Errors
///
/// When the client cannot be made.
pub fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_mins(1))
        .build()
        .map_err(|error| format!("the HTTP client: {error}"))
}

/// Fetches the file of `pin` to `to`, unless the file there matches it, telling how many of
/// its bytes are there as they come. Stops when `stop` is set.
///
/// # Errors
///
/// When the publisher does not hand the file over, it does not match its pin, it cannot be
/// written, or the fetch was stopped ([`STOPPED`]).
pub async fn fetch(
    http: &reqwest::Client,
    pin: &Pin,
    to: &Path,
    stop: &AtomicBool,
    mut told: impl FnMut(u64),
) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.to_owned());
    }
    if matches(to, pin)? {
        told(pin.size);
        return Ok(());
    }
    let part = to.with_extension("part");
    let result = download(http, pin, &part, stop, &mut told).await;
    let result = result.and_then(|sha256| {
        if sha256 == pin.sha256 {
            std::fs::rename(&part, to).map_err(|error| format!("{}: {error}", to.display()))
        } else {
            Err(format!(
                "{}: its SHA-256 is {sha256}, not the {} pinned",
                pin.url, pin.sha256
            ))
        }
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Whether the file at `to` is the one `pin` pins.
fn matches(to: &Path, pin: &Pin) -> Result<bool, String> {
    let failed = |error: std::io::Error| format!("{}: {error}", to.display());
    match std::fs::metadata(to) {
        Ok(found) if found.len() == pin.size => {}
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(failed(error)),
    }
    let mut file = std::fs::File::open(to).map_err(failed)?;
    let mut whole = Sha256::new();
    let mut chunk = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut chunk).map_err(failed)?;
        if read == 0 {
            break;
        }
        whole.update(&chunk[..read]);
    }
    Ok(hex(&whole.finalize()) == pin.sha256)
}

/// Fetches the file of `pin` into `part`, and answers with its SHA-256.
async fn download(
    http: &reqwest::Client,
    pin: &Pin,
    part: &Path,
    stop: &AtomicBool,
    told: &mut impl FnMut(u64),
) -> Result<String, String> {
    let failed = |error: reqwest::Error| format!("{}: {}", pin.url, crate::whole(&error));
    let mut answer = http.get(&pin.url).send().await.map_err(failed)?;
    let status = answer.status();
    if !status.is_success() {
        return Err(format!("{}: HTTP {status}", pin.url));
    }
    let written = |error: std::io::Error| format!("{}: {error}", part.display());
    let mut file = std::fs::File::create(part).map_err(written)?;
    let mut whole = Sha256::new();
    let mut come: u64 = 0;
    loop {
        // a publisher that keeps silent does not keep the fetch from stopping
        let next = tokio::time::timeout(LOOK, answer.chunk()).await;
        if stop.load(Ordering::Relaxed) {
            return Err(STOPPED.to_owned());
        }
        let Ok(next) = next else {
            continue;
        };
        let Some(chunk) = next.map_err(failed)? else {
            break;
        };
        come += chunk.len() as u64;
        if come > pin.size {
            return Err(format!(
                "{}: it has more than the {} bytes pinned",
                pin.url, pin.size
            ));
        }
        whole.update(&chunk);
        file.write_all(&chunk).map_err(written)?;
        told(come);
    }
    file.sync_all().map_err(written)?;
    if come != pin.size {
        return Err(format!(
            "{}: it has {come} bytes, not the {} pinned",
            pin.url, pin.size
        ));
    }
    Ok(hex(&whole.finalize()))
}

/// `bytes` in lowercase hexadecimal.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, extract::State, http::HeaderMap, routing::get};
    use std::sync::{Arc, Mutex};

    /// What the stand-in publisher was asked: the browser's name of each request.
    type Asked = Arc<Mutex<Vec<String>>>;

    /// Serves `body` at `/file` and 404 elsewhere, writing down each request.
    async fn publisher(body: &'static [u8]) -> (String, Asked) {
        let asked: Asked = Arc::default();
        let app = Router::new()
            .route(
                "/file",
                get(
                    move |State(asked): State<Asked>, headers: HeaderMap| async move {
                        let agent = headers
                            .get("user-agent")
                            .and_then(|value| value.to_str().ok())
                            .unwrap_or_default()
                            .to_owned();
                        asked.lock().unwrap().push(agent);
                        body
                    },
                ),
            )
            .with_state(Arc::clone(&asked));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await });
        (format!("http://{address}"), asked)
    }

    fn pin(url: &str, body: &[u8]) -> Pin {
        Pin {
            url: url.to_owned(),
            sha256: hex(&Sha256::digest(body)),
            size: body.len() as u64,
            license: "MIT".into(),
            home: None,
        }
    }

    const BODY: &[u8] = b"tag,danbooru_category\nlighthouse,general\n";

    #[tokio::test]
    async fn a_file_is_fetched_as_a_browser_and_kept_once_it_matches_its_pin() {
        let (base, asked) = publisher(BODY).await;
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        let mut seen = Vec::new();
        fetch(
            &client().unwrap(),
            &pin(&format!("{base}/file"), BODY),
            &to,
            &AtomicBool::new(false),
            |bytes| {
                seen.push(bytes);
            },
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
        assert_eq!(seen.last(), Some(&(BODY.len() as u64)));
        assert!(
            asked.lock().unwrap()[0].contains("Chrome/"),
            "{:?}",
            asked.lock().unwrap()
        );
        let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(left.len(), 1, "no part is left");
    }

    #[tokio::test]
    async fn a_file_already_there_that_matches_is_not_fetched_again() {
        let (base, asked) = publisher(BODY).await;
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        std::fs::write(&to, BODY).unwrap();
        fetch(
            &client().unwrap(),
            &pin(&format!("{base}/file"), BODY),
            &to,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert!(asked.lock().unwrap().is_empty());
        // one that does not match is fetched over
        std::fs::write(&to, b"something else of another size").unwrap();
        fetch(
            &client().unwrap(),
            &pin(&format!("{base}/file"), BODY),
            &to,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_file_that_does_not_match_its_pin_is_not_kept() {
        let (base, _) = publisher(BODY).await;
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        let mut wrong = pin(
            &format!("{base}/file"),
            b"other content of the same size here!!!!!!",
        );
        wrong.size = BODY.len() as u64;
        let error = fetch(
            &client().unwrap(),
            &wrong,
            &to,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        let mut short = pin(&format!("{base}/file"), BODY);
        short.size += 1;
        let error = fetch(
            &client().unwrap(),
            &short,
            &to,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains("bytes"), "{error}");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            0,
            "nothing is kept"
        );
    }

    #[tokio::test]
    async fn a_refusal_of_the_publisher_is_told_with_the_address() {
        let (base, _) = publisher(BODY).await;
        let dir = tempfile::tempdir().unwrap();
        let url = format!("{base}/missing");
        let error = fetch(
            &client().unwrap(),
            &pin(&url, BODY),
            &dir.path().join("x"),
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains(&url) && error.contains("404"), "{error}");
    }

    #[tokio::test]
    async fn a_stopped_fetch_says_so_and_keeps_nothing() {
        let (base, _) = publisher(BODY).await;
        let dir = tempfile::tempdir().unwrap();
        let error = fetch(
            &client().unwrap(),
            &pin(&format!("{base}/file"), BODY),
            &dir.path().join("x"),
            &AtomicBool::new(true),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(error, STOPPED);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
