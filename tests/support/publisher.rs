//! A stand-in for the places the sources of the tag dictionary are published at, on a port of
//! its own: it answers each path with the body it was given, or holds a body back halfway until
//! it is let go, answers 404 for other paths, and writes down the browser's name of each
//! request.
use std::{
    collections::HashMap,
    io::{BufRead as _, BufReader, Write as _},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// What the stand-in answers at a path.
#[derive(Debug, Clone)]
pub enum Route {
    /// The whole body.
    Body(Vec<u8>),
    /// Half the body, then the rest once the stand-in is let go.
    Held(Vec<u8>),
}

pub struct Publisher {
    pub base: String,
    routes: Arc<Mutex<HashMap<String, Route>>>,
    agents: Arc<Mutex<Vec<String>>>,
    released: Arc<AtomicBool>,
}

impl Publisher {
    /// Answers each of `routes` by its path ("/taxonomy").
    pub fn start(routes: Vec<(String, Route)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port for the stand-in");
        let base = format!(
            "http://{}",
            listener.local_addr().expect("the stand-in has an address")
        );
        let routes = Arc::new(Mutex::new(routes.into_iter().collect::<HashMap<_, _>>()));
        let agents = Arc::new(Mutex::new(Vec::new()));
        let released = Arc::new(AtomicBool::new(false));
        let (served, told, free) = (
            Arc::clone(&routes),
            Arc::clone(&agents),
            Arc::clone(&released),
        );
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (served, told, free) =
                    (Arc::clone(&served), Arc::clone(&told), Arc::clone(&free));
                thread::spawn(move || answer(stream, &served, &told, &free));
            }
        });
        Self {
            base,
            routes,
            agents,
            released,
        }
    }

    /// Answers at `path` as `route` says from now on.
    pub fn set(&self, path: &str, route: Route) {
        self.routes
            .lock()
            .expect("the routes")
            .insert(path.to_owned(), route);
    }

    /// The body answered at `path`.
    pub fn body(&self, path: &str) -> Vec<u8> {
        match self.routes.lock().expect("the routes").get(path) {
            Some(Route::Body(body) | Route::Held(body)) => body.clone(),
            None => Vec::new(),
        }
    }

    /// Lets the bodies held back go on.
    pub fn release(&self) {
        self.released.store(true, Ordering::Relaxed);
    }

    /// The browser's name of each request so far.
    pub fn agents(&self) -> Vec<String> {
        self.agents.lock().expect("the agents").clone()
    }
}

fn answer(
    stream: TcpStream,
    routes: &Mutex<HashMap<String, Route>>,
    agents: &Mutex<Vec<String>>,
    released: &AtomicBool,
) {
    let mut reader = BufReader::new(stream.try_clone().expect("the stream can be shared"));
    let mut line = String::new();
    if reader.read_line(&mut line).is_err() {
        return;
    }
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("user-agent")
        {
            agents
                .lock()
                .expect("the agents")
                .push(value.trim().to_owned());
        }
    }
    let route = routes.lock().expect("the routes").get(&path).cloned();
    let mut stream = stream;
    let Some(route) = route else {
        let _ = stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let (Route::Body(body) | Route::Held(body)) = &route;
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    if let Route::Held(_) = route {
        let half = body.len() / 2;
        if stream.write_all(&body[..half]).is_err() || stream.flush().is_err() {
            return;
        }
        while !released.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = stream.write_all(&body[half..]);
        return;
    }
    let _ = stream.write_all(body);
}
