//! Where the programs of the desk keep their files when nobody says otherwise: the places the
//! system has for them, on Linux (the XDG directories) and on Windows (the application data
//! folders). The server and the launcher share it, so that each finds the other's files.
use std::{ffi::OsString, path::PathBuf};

/// The name the desk's folders and files go by in the places of the system.
const NAME: &str = "image-desk";
/// The settings file of the server in the settings folder of the desk.
const CONFIG_FILE: &str = "config.yaml";
/// The settings file of the launcher, beside the server's.
const LAUNCHER_FILE: &str = "launcher.yaml";
/// The log of the launcher, in the state directory of the desk.
const LAUNCHER_LOG: &str = "launcher.log";

/// What the server keeps in its state directory, by name. On Windows the state directory is by
/// default the launcher's install folder too, so these names stay apart from the launcher's.
pub mod in_state {
    /// The database (SQLite, with its `-wal` and `-shm` files beside it).
    pub const DATABASE: &str = "image-desk.sqlite3";
    /// The drafts and the finished pictures.
    pub const PICTURES: &str = "pictures";
    /// The tag dictionary (SQLite).
    pub const TAG_DICTIONARY: &str = "tags.sqlite3";
    /// The folder the sources of the tag dictionary are fetched into.
    pub const TAG_FETCH: &str = "tags-fetch";
    /// The pictures another tool handed in, until the user takes or throws them away.
    pub const INBOX: &str = "inbox";
    /// `ControlNet` guidance images (`OpenPose` / Depth / Normal etc.), kept apart from the shelf.
    pub const CONTROL_IMAGES: &str = "control-images";
    /// 360-degree turnaround videos, extracted multiview frames, and VGGT geometry outputs.
    pub const TURNAROUNDS: &str = "turnarounds";
    /// Generated and imported 3D character models (`raw.glb`, `rigged.*`, `preview.webp`).
    pub const MODELS_3D: &str = "models3d";

    /// Every name the server keeps in its state directory.
    pub const ALL: [&str; 8] = [
        DATABASE,
        PICTURES,
        TAG_DICTIONARY,
        TAG_FETCH,
        INBOX,
        CONTROL_IMAGES,
        TURNAROUNDS,
        MODELS_3D,
    ];
}

/// The server's executable in the folder `folder`: the launcher looks for it beside itself.
#[must_use]
pub fn server_program(folder: &std::path::Path, system: System) -> PathBuf {
    folder.join(match system {
        System::Unix => NAME.to_owned(),
        System::Windows => format!("{NAME}.exe"),
    })
}

/// Whose conventions the places follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// Linux and other Unix systems: the XDG base directories.
    Unix,
    /// Windows: the roaming and the local application data folders.
    Windows,
}

impl System {
    /// The system this build runs on.
    #[must_use]
    pub const fn this() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// The settings file of the server when none is given: `config.yaml` in the settings folder
/// of the desk. `None` when the environment names no folder to put it in.
pub fn config(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(settings_folder(system, &var)?.join(CONFIG_FILE))
}

/// The settings file of the launcher: `launcher.yaml` beside the settings file of the server.
/// `None` when the environment names no folder to put it in.
pub fn launcher(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(settings_folder(system, &var)?.join(LAUNCHER_FILE))
}

/// The state directory of the server when none is given: the folder of the desk among the
/// state of the user. `None` when the environment names no folder to put it in.
pub fn state(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = match system {
        System::Unix => xdg(&var, "XDG_STATE_HOME", &[".local", "state"]),
        System::Windows => set(&var, "LOCALAPPDATA"),
    }?;
    Some(folder.join(NAME))
}

/// The log of the launcher: `launcher.log` in the state directory of the desk. `None` when the
/// environment names no folder to put it in.
pub fn launcher_log(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    Some(state(system, var)?.join(LAUNCHER_LOG))
}

/// The folder the launcher installs into (ComfyUI, the models and the server) when the user
/// has chosen none: the folder of the desk among the data of the user, which on Windows stays
/// on this machine. `None` when the environment names no folder to put it in.
pub fn install(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = match system {
        System::Unix => xdg(&var, "XDG_DATA_HOME", &[".local", "share"]),
        System::Windows => set(&var, "LOCALAPPDATA"),
    }?;
    Some(folder.join(NAME))
}

/// The settings folder of the desk, which roams with the user on Windows.
fn settings_folder(system: System, var: &impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = match system {
        System::Unix => xdg(var, "XDG_CONFIG_HOME", &[".config"]),
        System::Windows => set(var, "APPDATA"),
    }?;
    Some(folder.join(NAME))
}

/// The folder the variable `key` names, when it names one.
fn set(var: &impl Fn(&str) -> Option<OsString>, key: &str) -> Option<PathBuf> {
    var(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The XDG base directory `key` names, or `under_home` in HOME when it names none. The XDG
/// specification has a relative path in it ignored.
fn xdg(var: &impl Fn(&str) -> Option<OsString>, key: &str, under_home: &[&str]) -> Option<PathBuf> {
    set(var, key)
        .filter(|folder| folder.is_absolute())
        .or_else(|| {
            let home = set(var, "HOME")?;
            Some(under_home.iter().fold(home, |path, part| path.join(part)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> + use<> {
        let map: HashMap<String, OsString> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), OsString::from(value)))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn on_unix_the_xdg_directories_are_used() {
        let vars = env(&[
            ("XDG_CONFIG_HOME", "/x/config"),
            ("XDG_STATE_HOME", "/x/state"),
            ("XDG_DATA_HOME", "/x/data"),
            ("HOME", "/home/one"),
        ]);
        assert_eq!(
            config(System::Unix, &vars),
            Some(PathBuf::from("/x/config/image-desk/config.yaml"))
        );
        assert_eq!(
            launcher(System::Unix, &vars),
            Some(PathBuf::from("/x/config/image-desk/launcher.yaml"))
        );
        assert_eq!(
            state(System::Unix, &vars),
            Some(PathBuf::from("/x/state/image-desk"))
        );
        assert_eq!(
            launcher_log(System::Unix, &vars),
            Some(PathBuf::from("/x/state/image-desk/launcher.log"))
        );
        assert_eq!(
            install(System::Unix, &vars),
            Some(PathBuf::from("/x/data/image-desk"))
        );
    }

    #[test]
    fn on_unix_home_stands_in_for_an_unset_empty_or_relative_xdg_directory() {
        for xdg in [None, Some(""), Some("relative/dir")] {
            let mut pairs = vec![("HOME", "/home/one")];
            if let Some(xdg) = xdg {
                pairs.extend([
                    ("XDG_CONFIG_HOME", xdg),
                    ("XDG_STATE_HOME", xdg),
                    ("XDG_DATA_HOME", xdg),
                ]);
            }
            let vars = env(&pairs);
            assert_eq!(
                config(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.config/image-desk/config.yaml")),
                "{xdg:?}"
            );
            assert_eq!(
                launcher(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.config/image-desk/launcher.yaml")),
                "{xdg:?}"
            );
            assert_eq!(
                state(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.local/state/image-desk")),
                "{xdg:?}"
            );
            assert_eq!(
                install(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.local/share/image-desk")),
                "{xdg:?}"
            );
        }
    }

    #[test]
    fn on_windows_the_settings_roam_and_the_state_and_the_install_stay_local() {
        let roaming = r"C:\Users\one\AppData\Roaming";
        let local = r"C:\Users\one\AppData\Local";
        let vars = env(&[
            ("APPDATA", roaming),
            ("LOCALAPPDATA", local),
            ("XDG_CONFIG_HOME", "/x/config"),
            ("XDG_STATE_HOME", "/x/state"),
            ("XDG_DATA_HOME", "/x/data"),
            ("HOME", "/home/one"),
        ]);
        let settings = PathBuf::from(roaming).join("image-desk");
        assert_eq!(
            config(System::Windows, &vars),
            Some(settings.join("config.yaml"))
        );
        assert_eq!(
            launcher(System::Windows, &vars),
            Some(settings.join("launcher.yaml"))
        );
        assert_eq!(
            state(System::Windows, &vars),
            Some(PathBuf::from(local).join("image-desk"))
        );
        assert_eq!(
            launcher_log(System::Windows, &vars),
            Some(PathBuf::from(local).join("image-desk").join("launcher.log"))
        );
        assert_eq!(
            install(System::Windows, &vars),
            Some(PathBuf::from(local).join("image-desk"))
        );
    }

    #[test]
    fn without_a_folder_in_the_environment_there_is_no_place() {
        let unset = env(&[("APPDATA", ""), ("LOCALAPPDATA", ""), ("HOME", "")]);
        for system in [System::Unix, System::Windows] {
            assert_eq!(config(system, &unset), None, "{system:?}");
            assert_eq!(launcher(system, &unset), None, "{system:?}");
            assert_eq!(state(system, &unset), None, "{system:?}");
            assert_eq!(launcher_log(system, &unset), None, "{system:?}");
            assert_eq!(install(system, &unset), None, "{system:?}");
        }
    }

    #[test]
    fn the_server_lies_beside_the_launcher_by_the_name_of_its_system() {
        let folder = std::path::Path::new("/opt/image-desk");
        assert_eq!(
            server_program(folder, System::Unix),
            folder.join("image-desk")
        );
        assert_eq!(
            server_program(folder, System::Windows),
            folder.join("image-desk.exe")
        );
    }
}
