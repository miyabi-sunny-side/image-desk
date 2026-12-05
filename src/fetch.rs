//! Fetching a file the desk keeps (a source of the tag dictionary, a LoRA), checked against what
//! it is known to be: its size and SHA-256. It comes into a part beside its place
//! (`<name>.part`) and takes its place once it checks. A fetch that is stopped, cut off or ended
//! with the desk leaves its part, and the next one asks for the rest of it by range; a file
//! already in its place that checks is not fetched again.
use image_desk_catalog::USER_AGENT;
use sha2::{Digest as _, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

/// How often a fetch looks whether it is to stop while the publisher keeps silent.
const LOOK: Duration = Duration::from_millis(250);

/// What is said when a fetch was stopped.
pub const STOPPED: &str = "stopped";

/// What is said when the publisher asks for a login: a key is needed.
pub const LOGIN: &str = "the publisher asks for a login: give it an API key";

/// The HTTP client of the fetches: no bound on how long a whole file takes, only on how long
/// the publisher may keep silent. It follows redirects, and leaves a key behind when one leads
/// to another host.
///
/// # Errors
///
/// When the client cannot be made.
pub fn client() -> Result<reqwest::Client, String> {
    client_with_redirect(reqwest::redirect::Policy::default())
}

/// Builds an HTTP client with the desk's standard user agent and timeouts and a custom redirect
/// `policy`.
///
/// # Errors
///
/// When the client cannot be made.
pub fn client_with_redirect(policy: reqwest::redirect::Policy) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_mins(1))
        .redirect(policy)
        .build()
        .map_err(|error| format!("the HTTP client: {error}"))
}

/// A file as it is known: where it is fetched from, its SHA-256 (in hexadecimal, of either
/// case) and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known<'a> {
    pub url: &'a str,
    pub sha256: &'a str,
    pub size: u64,
}

/// The part a file to be at `to` comes into.
#[must_use]
pub fn part(to: &Path) -> PathBuf {
    let mut part = to.as_os_str().to_owned();
    part.push(".part");
    PathBuf::from(part)
}

/// Fetches the file `known` to `to`, unless the file there checks already, telling how many of
/// its bytes are there as they come. A `key` is sent as a bearer token. Stops when `stop` is
/// set, keeping what came.
///
/// # Errors
///
/// When the publisher does not hand the file over ([`LOGIN`] when it asks for a login), it does
/// not check, it cannot be written, or the fetch was stopped ([`STOPPED`]).
pub async fn fetch(
    http: &reqwest::Client,
    known: Known<'_>,
    to: &Path,
    key: Option<&str>,
    stop: &AtomicBool,
    mut told: impl FnMut(u64),
) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.to_owned());
    }
    if checks(to, known)? {
        told(known.size);
        return Ok(());
    }
    let part = part(to);
    let mut fetched = download(http, known, &part, key, stop, &mut told).await;
    if matches!(fetched, Err(Failed::Again)) {
        // the publisher has nothing beyond the part: all of it is asked for anew, once
        remove(&part)?;
        fetched = download(http, known, &part, key, stop, &mut told).await;
    }
    match fetched {
        Ok(sha256) if sha256.eq_ignore_ascii_case(known.sha256) => {
            std::fs::rename(&part, to).map_err(|error| format!("{}: {error}", to.display()))
        }
        Ok(sha256) => {
            remove(&part)?;
            Err(format!(
                "{}: its SHA-256 is {sha256}, not the {} known",
                known.url,
                known.sha256.to_lowercase()
            ))
        }
        Err(Failed::Keep(why)) => Err(why),
        Err(Failed::Drop(why)) => {
            remove(&part)?;
            Err(why)
        }
        Err(Failed::Again) => {
            remove(&part)?;
            Err(format!("{}: HTTP 416", known.url))
        }
    }
}

/// Why a fetch did not end with the file.
enum Failed {
    /// What came is kept, for the next fetch to go on from.
    Keep(String),
    /// What came is let go.
    Drop(String),
    /// The publisher has nothing from where the part ends.
    Again,
}

/// Removes the file at `path`, if it is there.
fn remove(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Whether the file at `to` is the one `known`.
fn checks(to: &Path, known: Known) -> Result<bool, String> {
    match std::fs::metadata(to) {
        Ok(found) if found.len() == known.size => {}
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(format!("{}: {error}", to.display())),
    }
    let mut whole = Sha256::new();
    hash(to, &mut whole)?;
    Ok(hex(&whole.finalize()).eq_ignore_ascii_case(known.sha256))
}

/// Adds the bytes of the file at `path` to `whole`.
fn hash(path: &Path, whole: &mut Sha256) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("{}: {error}", path.display());
    let mut file = File::open(path).map_err(failed)?;
    let mut chunk = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut chunk).map_err(failed)?;
        if read == 0 {
            return Ok(());
        }
        whole.update(&chunk[..read]);
    }
}

/// Fetches the file `known` into `part`, from where the part ends, and answers with its
/// SHA-256.
async fn download(
    http: &reqwest::Client,
    known: Known<'_>,
    part: &Path,
    key: Option<&str>,
    stop: &AtomicBool,
    told: &mut impl FnMut(u64),
) -> Result<String, Failed> {
    let url = known.url;
    // the error of a request after a redirect would tell the address it was sent on to
    let failed = |error: reqwest::Error| {
        Failed::Keep(format!("{url}: {}", crate::whole(&error.without_url())))
    };
    let mut from = std::fs::metadata(part).map_or(0, |found| found.len());
    if from >= known.size {
        remove(part).map_err(Failed::Drop)?;
        from = 0;
    }
    let mut request = http.get(url);
    if from > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={from}-"));
    }
    if let Some(key) = key {
        request = request.bearer_auth(key);
    }
    let mut answer = request.send().await.map_err(failed)?;
    if answer.url().path().starts_with("/login") {
        return Err(Failed::Keep(LOGIN.to_owned()));
    }
    let status = answer.status().as_u16();
    let written = |error: std::io::Error| Failed::Keep(format!("{}: {error}", part.display()));
    let mut whole = Sha256::new();
    let mut file = match status {
        200 => {
            from = 0;
            File::create(part).map_err(written)?
        }
        206 => {
            let range = answer
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok());
            let asked = format!("bytes {from}-{}/{}", known.size - 1, known.size);
            if range != Some(asked.as_str()) {
                return Err(Failed::Drop(format!(
                    "{url}: it answered the range {}, not {asked}",
                    range.unwrap_or("none")
                )));
            }
            hash(part, &mut whole).map_err(Failed::Keep)?;
            OpenOptions::new()
                .append(true)
                .open(part)
                .map_err(written)?
        }
        416 if from > 0 => return Err(Failed::Again),
        _ => return Err(Failed::Keep(format!("{url}: HTTP {status}"))),
    };
    let mut come = from;
    told(come);
    loop {
        // a publisher that keeps silent does not keep the fetch from stopping
        let next = tokio::time::timeout(LOOK, answer.chunk()).await;
        if stop.load(Ordering::Relaxed) {
            return Err(Failed::Keep(STOPPED.to_owned()));
        }
        let Ok(next) = next else {
            continue;
        };
        let Some(chunk) = next.map_err(failed)? else {
            break;
        };
        come += chunk.len() as u64;
        if come > known.size {
            return Err(Failed::Drop(format!(
                "{url}: it has more than the {} bytes known",
                known.size
            )));
        }
        whole.update(&chunk);
        file.write_all(&chunk).map_err(written)?;
        told(come);
    }
    file.sync_all().map_err(written)?;
    if come != known.size {
        return Err(Failed::Drop(format!(
            "{url}: it has {come} bytes, not the {} known",
            known.size
        )));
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
    use std::{
        io::{BufRead as _, BufReader},
        net::{TcpListener, TcpStream},
        sync::{Arc, Mutex},
    };

    /// What the stand-in publisher was asked: the browser's name, the range and the
    /// authorization of each request.
    type Asked = Arc<Mutex<Vec<Request>>>;

    /// The browser's name, the range and the authorization of a request.
    type Request = (String, Option<String>, Option<String>);

    /// Serves `body` at `/file` (by range when asked), at `/whole` whatever range is asked, a
    /// redirect to `/file` at `/moved`, the login of Civitai at `/gated`, and 401 at `/locked`
    /// unless the key `secret` comes with the request. Once `cut` bytes of a body are sent, it
    /// keeps silent.
    fn publisher(body: &'static [u8], cut: Option<usize>) -> (String, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let asked: Asked = Arc::default();
        let noted = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let noted = Arc::clone(&noted);
                std::thread::spawn(move || answer(stream, body, cut, &noted));
            }
        });
        (base, asked)
    }

    fn answer(stream: TcpStream, body: &[u8], cut: Option<usize>, asked: &Mutex<Vec<Request>>) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() {
            return;
        }
        let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
        let (mut agent, mut range, mut key) = (String::new(), None, None);
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':') {
                let value = value.trim().to_owned();
                match name.to_ascii_lowercase().as_str() {
                    "user-agent" => agent = value,
                    "range" => range = Some(value),
                    "authorization" => key = Some(value),
                    _ => {}
                }
            }
        }
        let mut stream = stream;
        let mut head = |status: &str, extra: &str, length: usize| {
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n{extra}\r\n"
            );
        };
        let redirect = |to: &str| format!("Location: {to}\r\n");
        let whole = match path.as_str() {
            "/moved" => return head("307 Temporary Redirect", &redirect("/file"), 0),
            "/gated" => {
                return head(
                    "307 Temporary Redirect",
                    &redirect("/login?reason=download-auth"),
                    0,
                );
            }
            "/login" => {
                head("200 OK", "", 4);
                let _ = stream.write_all(b"html");
                return;
            }
            "/file" => false,
            "/whole" => true,
            "/locked" if key.as_deref() == Some("Bearer secret") => true,
            "/locked" => {
                asked.lock().unwrap().push((agent, range, key));
                return head("401 Unauthorized", "", 0);
            }
            _ => return head("404 Not Found", "", 0),
        };
        asked.lock().unwrap().push((agent, range.clone(), key));
        let from = range
            .as_deref()
            .filter(|_| !whole)
            .and_then(|range| range.strip_prefix("bytes="))
            .and_then(|range| range.strip_suffix('-'))
            .and_then(|from| from.parse::<usize>().ok());
        let bytes = match from {
            Some(from) if from >= body.len() => return head("416 Range Not Satisfiable", "", 0),
            Some(from) => {
                let extra = format!(
                    "Content-Range: bytes {from}-{}/{}\r\n",
                    body.len() - 1,
                    body.len()
                );
                head("206 Partial Content", &extra, body.len() - from);
                &body[from..]
            }
            None => {
                head("200 OK", "", body.len());
                body
            }
        };
        let sent = cut.map_or(bytes, |cut| &bytes[..cut.min(bytes.len())]);
        let _ = stream.write_all(sent);
        let _ = stream.flush();
        if cut.is_some() {
            // keeps silent until the one asking lets go
            std::thread::sleep(Duration::from_secs(20));
        }
    }

    fn known<'a>(url: &'a str, sha256: &'a str, size: u64) -> Known<'a> {
        Known { url, sha256, size }
    }

    const BODY: &[u8] = b"tag,danbooru_category\nlighthouse,general\nsky,general\ncloud,general\n";

    fn sum(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    #[tokio::test]
    async fn a_file_is_fetched_as_a_browser_and_kept_once_it_checks() {
        let (base, asked) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        let mut seen = Vec::new();
        let url = format!("{base}/moved");
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY).to_uppercase(), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |bytes| seen.push(bytes),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
        assert_eq!(seen.last(), Some(&(BODY.len() as u64)));
        let asked = asked.lock().unwrap();
        assert!(asked[0].0.contains("Chrome/"), "{asked:?}");
        assert_eq!(
            (&asked[0].1, &asked[0].2),
            (&None, &None),
            "all of it, without a key"
        );
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no part is left"
        );
    }

    #[tokio::test]
    async fn a_file_already_there_that_checks_is_not_fetched_again() {
        let (base, asked) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        std::fs::write(&to, BODY).unwrap();
        let url = format!("{base}/file");
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert!(asked.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_stopped_fetch_keeps_what_came_and_the_next_asks_for_the_rest() {
        let (base, asked) = publisher(BODY, Some(20));
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("lora.safetensors");
        let url = format!("{base}/file");
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let fetching = {
            let to = to.clone();
            let url = url.clone();
            tokio::spawn(async move {
                fetch(
                    &client().unwrap(),
                    known(&url, &sum(BODY), BODY.len() as u64),
                    &to,
                    None,
                    &stopping,
                    |_| {},
                )
                .await
            })
        };
        // the publisher keeps silent after 20 bytes
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while std::fs::metadata(part(&to)).map_or(0, |found| found.len()) < 20 {
            assert!(std::time::Instant::now() < deadline, "the first bytes came");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        stop.store(true, Ordering::Relaxed);
        assert_eq!(fetching.await.unwrap().unwrap_err(), STOPPED);
        assert_eq!(
            std::fs::read(part(&to)).unwrap(),
            &BODY[..20],
            "what came is kept"
        );

        let (rest, asked_rest) = publisher(BODY, None);
        let url = format!("{rest}/file");
        let mut seen = Vec::new();
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |bytes| seen.push(bytes),
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
        assert_eq!(
            asked_rest.lock().unwrap()[0].1.as_deref(),
            Some("bytes=20-")
        );
        assert_eq!(seen.first(), Some(&20), "told from what was there");
        assert!(!part(&to).exists());
        drop(asked);
    }

    #[tokio::test]
    async fn a_publisher_that_hands_the_whole_file_over_again_is_taken_from_its_start() {
        let (base, _) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("lora.safetensors");
        std::fs::write(part(&to), &BODY[..10]).unwrap();
        let url = format!("{base}/whole");
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_part_as_long_as_the_file_or_longer_is_let_go() {
        let (base, _) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("lora.safetensors");
        std::fs::write(part(&to), [b'x'; 200]).unwrap();
        let url = format!("{base}/file");
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), BODY);
    }

    #[tokio::test]
    async fn a_file_that_does_not_check_is_not_kept() {
        let (base, _) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("taxonomy");
        let url = format!("{base}/file");
        let error = fetch(
            &client().unwrap(),
            known(&url, &sum(b"other"), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains("SHA-256"), "{error}");
        let error = fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64 + 1),
            &to,
            None,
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
    async fn a_key_is_sent_as_a_bearer_token_and_a_login_asked_for_is_told() {
        let (base, asked) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("lora.safetensors");
        let url = format!("{base}/locked");
        let error = fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains("401") && error.contains(&url), "{error}");
        fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &to,
            Some("secret"),
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap();
        assert_eq!(
            asked.lock().unwrap().last().unwrap().2.as_deref(),
            Some("Bearer secret")
        );
        let gated = format!("{base}/gated");
        let error = fetch(
            &client().unwrap(),
            known(&gated, &sum(BODY), BODY.len() as u64),
            &dir.path().join("gated"),
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(error, LOGIN);
    }

    #[tokio::test]
    async fn a_refusal_of_the_publisher_is_told_with_the_address() {
        let (base, _) = publisher(BODY, None);
        let dir = tempfile::tempdir().unwrap();
        let url = format!("{base}/missing");
        let error = fetch(
            &client().unwrap(),
            known(&url, &sum(BODY), BODY.len() as u64),
            &dir.path().join("x"),
            None,
            &AtomicBool::new(false),
            |_| {},
        )
        .await
        .unwrap_err();
        assert!(error.contains(&url) && error.contains("404"), "{error}");
    }

    #[tokio::test]
    async fn a_fetch_stopped_before_it_began_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let error = fetch(
            &client().unwrap(),
            known("http://127.0.0.1:9/x", &sum(BODY), 1),
            &dir.path().join("x"),
            None,
            &AtomicBool::new(true),
            |_| {},
        )
        .await
        .unwrap_err();
        assert_eq!(error, STOPPED);
    }
}
