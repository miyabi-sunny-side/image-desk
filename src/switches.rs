//! The parts of the desk the environment of a run turns on, read once at start.
use serde::Serialize;
use std::ffi::{OsStr, OsString};

/// Hands pictures on to video-desk.
pub const VIDEO_DESK: &str = image_desk_config::env::VIDEO_DESK;
/// Offers the restricted category dictionary. Each place the desk runs in says whether.
pub const RESTRICTED_CATEGORIES: &str = image_desk_config::env::RESTRICTED_CATEGORIES;

/// What is turned on. Both are off unless the environment turns them on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Switches {
    pub video_desk: bool,
    pub restricted_categories: bool,
}

/// The switches the environment `var` reads from sets. A value that is neither on nor off is
/// refused, naming the variable.
///
/// # Errors
///
/// Names the variable whose value is neither on nor off.
pub fn read(var: impl Fn(&str) -> Option<OsString>) -> Result<Switches, String> {
    Ok(Switches {
        video_desk: switch(VIDEO_DESK, var(VIDEO_DESK).as_deref())?,
        restricted_categories: switch(
            RESTRICTED_CATEGORIES,
            var(RESTRICTED_CATEGORIES).as_deref(),
        )?,
    })
}

/// One switch: off when unset; `on`, `true` or `1` turn it on, `off`, `false` or `0` off.
fn switch(name: &str, value: Option<&OsStr>) -> Result<bool, String> {
    let Some(value) = value else {
        return Ok(false);
    };
    match value.to_str() {
        Some("on" | "true" | "1") => Ok(true),
        Some("off" | "false" | "0") => Ok(false),
        _ => Err(format!(
            "{name} must be on or off, not {:?}",
            value.to_string_lossy()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unset_switch_is_off() {
        assert_eq!(switch(VIDEO_DESK, None), Ok(false));
        assert_eq!(read(|_| None), Ok(Switches::default()));
    }

    #[test]
    fn on_and_off_are_said_in_three_ways() {
        for on in ["on", "true", "1"] {
            assert_eq!(switch(VIDEO_DESK, Some(OsStr::new(on))), Ok(true), "{on}");
        }
        for off in ["off", "false", "0"] {
            assert_eq!(
                switch(VIDEO_DESK, Some(OsStr::new(off))),
                Ok(false),
                "{off}"
            );
        }
    }

    #[test]
    fn anything_else_is_refused_naming_the_variable() {
        for bad in ["", "yes", "ON", " on", "on ", "2", "enabled"] {
            let error = switch(RESTRICTED_CATEGORIES, Some(OsStr::new(bad)))
                .expect_err(&format!("{bad:?} was taken"));
            assert!(error.contains(RESTRICTED_CATEGORIES), "{bad:?}: {error}");
        }
    }

    #[test]
    fn each_switch_is_read_from_its_own_variable() {
        let only =
            |name: &'static str| move |key: &str| (key == name).then(|| OsString::from("on"));
        assert_eq!(
            read(only(VIDEO_DESK)),
            Ok(Switches {
                video_desk: true,
                restricted_categories: false
            })
        );
        assert_eq!(
            read(only(RESTRICTED_CATEGORIES)),
            Ok(Switches {
                video_desk: false,
                restricted_categories: true
            })
        );
        let broken = |key: &str| (key == VIDEO_DESK).then(|| OsString::from("maybe"));
        assert!(read(broken).is_err(), "a broken switch is not left off");
    }
}
