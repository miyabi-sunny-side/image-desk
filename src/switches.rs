//! The parts of the desk the environment of a run turns on, read once at start.
use serde::Serialize;
use std::ffi::{OsStr, OsString};

/// Hands pictures on to video-desk, at the address it gives.
pub const VIDEO_DESK: &str = image_desk_config::env::VIDEO_DESK;
/// Offers the restricted category dictionary. Each place the desk runs in says whether.
pub const RESTRICTED_CATEGORIES: &str = image_desk_config::env::RESTRICTED_CATEGORIES;

/// What is turned on. Both are off unless the environment turns them on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Switches {
    /// Pictures are handed on to video-desk: [`VIDEO_DESK`] gives its address.
    pub video_desk: bool,
    pub restricted_categories: bool,
}

/// The switches the environment `var` reads from sets. A value that is neither on nor off is
/// refused, naming the variable.
///
/// # Errors
///
/// Names the variable whose value is neither on nor off, or is no address of video-desk.
pub fn read(var: impl Fn(&str) -> Option<OsString>) -> Result<Switches, String> {
    Ok(Switches {
        video_desk: video_desk(&var)?.is_some(),
        restricted_categories: switch(
            RESTRICTED_CATEGORIES,
            var(RESTRICTED_CATEGORIES).as_deref(),
        )?,
    })
}

/// The address of the video-desk pictures are handed on to, which [`VIDEO_DESK`] in the
/// environment `var` reads from gives (`http://host:port`): none when it is unset, empty, `off`,
/// `false` or `0`.
///
/// # Errors
///
/// Names the variable when it is `on`, `true` or `1` (the switch of earlier versions, which
/// gives no address) or anything else that is no http or https address.
pub fn video_desk(var: impl Fn(&str) -> Option<OsString>) -> Result<Option<String>, String> {
    let Some(value) = var(VIDEO_DESK) else {
        return Ok(None);
    };
    let value = value.to_string_lossy();
    match value.trim() {
        "" | "off" | "false" | "0" => Ok(None),
        "on" | "true" | "1" => Err(format!(
            "{VIDEO_DESK} takes the address of video-desk now, such as http://127.0.0.1:5018, \
             not {value:?}"
        )),
        address if crate::config::is_web(address) => {
            Ok(Some(address.trim_end_matches('/').to_owned()))
        }
        _ => Err(format!(
            "{VIDEO_DESK} must be the http or https address of video-desk, or off, not {value:?}"
        )),
    }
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
        assert_eq!(switch(RESTRICTED_CATEGORIES, None), Ok(false));
        assert_eq!(read(|_| None), Ok(Switches::default()));
        assert_eq!(video_desk(|_| None), Ok(None));
    }

    #[test]
    fn on_and_off_are_said_in_three_ways() {
        for on in ["on", "true", "1"] {
            assert_eq!(
                switch(RESTRICTED_CATEGORIES, Some(OsStr::new(on))),
                Ok(true),
                "{on}"
            );
        }
        for off in ["off", "false", "0"] {
            assert_eq!(
                switch(RESTRICTED_CATEGORIES, Some(OsStr::new(off))),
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
    fn video_desk_is_handed_pictures_at_the_address_its_variable_gives() {
        let given = |value: &'static str| {
            move |key: &str| (key == VIDEO_DESK).then(|| OsString::from(value))
        };
        assert_eq!(
            video_desk(given("http://127.0.0.1:5018/")),
            Ok(Some("http://127.0.0.1:5018".to_owned()))
        );
        assert_eq!(
            read(given("https://video.example")),
            Ok(Switches {
                video_desk: true,
                restricted_categories: false
            })
        );
        for off in ["", "off", "false", "0"] {
            assert_eq!(video_desk(given(off)), Ok(None), "{off:?}");
            assert_eq!(
                read(given(off)).map(|switches| switches.video_desk),
                Ok(false),
                "{off:?}"
            );
        }
        // the switch of earlier versions says no address
        for on in ["on", "true", "1"] {
            let error = video_desk(given(on)).unwrap_err();
            assert!(
                error.contains(VIDEO_DESK) && error.contains("address"),
                "{on}: {error}"
            );
            assert!(read(given(on)).is_err(), "{on}");
        }
        let error = video_desk(given("video.example:5018")).unwrap_err();
        assert!(error.contains("http"), "{error}");
    }

    #[test]
    fn each_switch_is_read_from_its_own_variable() {
        let only =
            |name: &'static str| move |key: &str| (key == name).then(|| OsString::from("on"));
        assert_eq!(
            read(only(RESTRICTED_CATEGORIES)),
            Ok(Switches {
                video_desk: false,
                restricted_categories: true
            })
        );
        let broken = |key: &str| (key == RESTRICTED_CATEGORIES).then(|| OsString::from("maybe"));
        assert!(read(broken).is_err(), "a broken switch is not left off");
    }
}
