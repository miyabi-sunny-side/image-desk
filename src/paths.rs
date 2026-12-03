//! Where the desk keeps its settings and its state when the command line does not say: the
//! places the system has for them, on Linux (the XDG directories) and on Windows (the
//! application data folders).
use std::{ffi::OsString, path::PathBuf};

/// The name the desk's folders and files go by in the places of the system.
const NAME: &str = "image-desk";
/// The settings file in the settings folder of the desk.
const CONFIG_FILE: &str = "config.yaml";

/// Whose conventions the places follow.
#[derive(Clone, Copy, Debug)]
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

/// The settings file when none is given: `config.yaml` in the settings folder of the desk.
/// `None` when the environment names no folder to put it in.
pub fn config(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = match system {
        System::Unix => xdg(&var, "XDG_CONFIG_HOME", &[".config"]),
        System::Windows => set(&var, "APPDATA"),
    }?;
    Some(folder.join(NAME).join(CONFIG_FILE))
}

/// The state directory when none is given: the folder of the desk among the state of the
/// user. `None` when the environment names no folder to put it in.
pub fn state(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let folder = match system {
        System::Unix => xdg(&var, "XDG_STATE_HOME", &[".local", "state"]),
        System::Windows => set(&var, "LOCALAPPDATA"),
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
            ("HOME", "/home/one"),
        ]);
        assert_eq!(
            config(System::Unix, &vars),
            Some(PathBuf::from("/x/config/image-desk/config.yaml"))
        );
        assert_eq!(
            state(System::Unix, &vars),
            Some(PathBuf::from("/x/state/image-desk"))
        );
    }

    #[test]
    fn on_unix_home_stands_in_for_an_unset_empty_or_relative_xdg_directory() {
        for xdg in [None, Some(""), Some("relative/dir")] {
            let mut pairs = vec![("HOME", "/home/one")];
            if let Some(xdg) = xdg {
                pairs.extend([("XDG_CONFIG_HOME", xdg), ("XDG_STATE_HOME", xdg)]);
            }
            let vars = env(&pairs);
            assert_eq!(
                config(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.config/image-desk/config.yaml")),
                "{xdg:?}"
            );
            assert_eq!(
                state(System::Unix, &vars),
                Some(PathBuf::from("/home/one/.local/state/image-desk")),
                "{xdg:?}"
            );
        }
    }

    #[test]
    fn on_windows_the_settings_roam_and_the_state_stays_local() {
        let roaming = r"C:\Users\one\AppData\Roaming";
        let local = r"C:\Users\one\AppData\Local";
        let vars = env(&[
            ("APPDATA", roaming),
            ("LOCALAPPDATA", local),
            ("XDG_CONFIG_HOME", "/x/config"),
            ("XDG_STATE_HOME", "/x/state"),
            ("HOME", "/home/one"),
        ]);
        assert_eq!(
            config(System::Windows, &vars),
            Some(
                PathBuf::from(roaming)
                    .join("image-desk")
                    .join("config.yaml")
            )
        );
        assert_eq!(
            state(System::Windows, &vars),
            Some(PathBuf::from(local).join("image-desk"))
        );
    }

    #[test]
    fn without_a_folder_in_the_environment_there_is_no_place() {
        let unset = env(&[("APPDATA", ""), ("LOCALAPPDATA", ""), ("HOME", "")]);
        for system in [System::Unix, System::Windows] {
            assert_eq!(config(system, &unset), None, "{system:?}");
            assert_eq!(state(system, &unset), None, "{system:?}");
        }
    }
}
