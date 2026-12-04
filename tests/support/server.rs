//! The real binary of the desk, on a port the system chose and nothing else held, at home in a
//! directory the test gives: HOME and the XDG directories point into it, so that the desk finds
//! none of the settings and keeps none of the state of whoever runs the tests.
use std::{
    fs::File,
    net::TcpListener,
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

/// How often a process that ended at once is started again, on another port.
pub const TRIES: usize = 5;

/// How long a test waits for what the desk, a stand-in or the browser comes to before it fails:
/// long, as only a test that fails waits it out, and a busy machine may take a while.
pub const PATIENCE: Duration = Duration::from_mins(1);

/// A port the system chose as free. It may be taken again by the time it is bound, so whoever
/// binds it starts again on another when it was.
pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("the system gives a free port")
        .port()
}

/// The binary at home in `home`, with none of the switches of the desk set and its port not
/// yet given.
pub fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_image-desk"));
    command
        .current_dir(home)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env_remove("PORT")
        .env_remove("IMAGE_DESK_VIDEO_DESK")
        .env_remove("IMAGE_DESK_RESTRICTED_CATEGORIES")
        .env("LOG_LEVEL", "info");
    command
}

/// Has the program `command` starts be killed once the thread that starts it ends: a test that
/// is killed, aborts or hangs and is stopped drops nothing, and would leave it running.
pub fn ends_with_its_starter(command: &mut Command) -> &mut Command {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt as _;
        let starter = std::process::id();
        // SAFETY: between the fork and the exec, the closure calls prctl and getppid alone,
        // both async-signal-safe, and touches no memory the parent shares.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                // the starter ended before the death signal was asked for
                if libc::getppid().cast_unsigned() != starter {
                    return Err(std::io::Error::other("the test that started it is gone"));
                }
                Ok(())
            });
        }
    }
    command
}

/// Starts `command`, with what it says on stdout and on stderr going to the file `log`, to be
/// ended with the thread that starts it.
pub fn spawn(command: &mut Command, log: &Path) -> Child {
    let said = File::create(log).expect("the log of the binary can be made");
    ends_with_its_starter(command)
        .stderr(said.try_clone().expect("the log can be shared"))
        .stdout(said)
        .spawn()
        .expect("the binary starts")
}

pub struct Server {
    child: Child,
    pub port: u16,
}

impl Server {
    /// Starts the binary at home in `home`, as `configure` has it, and returns once it says
    /// that its port is its own. What it says goes to server.log in `home`.
    pub fn start(home: &Path, configure: impl Fn(&mut Command)) -> Self {
        let log = home.join("server.log");
        for _ in 0..TRIES {
            let port = free_port();
            let mut command = command(home);
            configure(&mut command);
            let mut child = spawn(command.env("PORT", port.to_string()), &log);
            // that the port answers is no sign, for another run may have got the same one
            let deadline = Instant::now() + PATIENCE;
            let ended = loop {
                if std::fs::read_to_string(&log)
                    .unwrap_or_default()
                    .contains("server listening")
                {
                    break false;
                }
                if child
                    .try_wait()
                    .expect("the server can be waited for")
                    .is_some()
                {
                    break true;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!("the server did not come up");
                }
                thread::sleep(Duration::from_millis(20));
            };
            if !ended {
                return Self { child, port };
            }
        }
        panic!(
            "the server did not start: {}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
