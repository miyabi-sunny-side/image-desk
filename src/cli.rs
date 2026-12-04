//! Command line of the server binary.
use std::{ffi::OsString, path::PathBuf};

pub const USAGE: &str = "usage: image-desk [--config FILE] [--state DIR]
       image-desk --version | --help

  --config FILE  the settings (default: config.yaml in the settings directory of the
                 user; the defaults when that file is missing)
  --state DIR    where the database and the pictures are kept (default: image-desk in
                 the state directory of the user)

Environment:
  PORT                              HTTP port (default 5020)
  LOG_LEVEL                         off, error, warn, info, debug or trace (default info)
  IMAGE_DESK_VIDEO_DESK             the address of the video-desk to hand pictures on to,
                                    such as http://127.0.0.1:5018 (default off)
  IMAGE_DESK_RESTRICTED_CATEGORIES  on or off: offer the restricted category dictionary
                                    (default off)";

#[derive(Debug, PartialEq, Eq)]
pub enum Cli {
    /// Serve, with the settings file and the state directory given, if they were.
    Serve {
        config: Option<PathBuf>,
        state: Option<PathBuf>,
    },
    Version,
    Help,
}

/// Reads the arguments after the name of the program.
///
/// # Errors
///
/// Tells what was wrong with an argument that is not one of [`USAGE`].
pub fn parse(args: &[OsString]) -> Result<Cli, String> {
    match args {
        [one] if one == "--version" || one == "-V" => return Ok(Cli::Version),
        [one] if one == "--help" || one == "-h" => return Ok(Cli::Help),
        _ => {}
    }
    let mut config = None;
    let mut state = None;
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let (place, what) = if arg == "--config" {
            (&mut config, "FILE")
        } else if arg == "--state" {
            (&mut state, "DIR")
        } else {
            return Err(format!("unexpected argument: {}", arg.to_string_lossy()));
        };
        let flag = arg.to_string_lossy();
        let value = args
            .next()
            .filter(|value| !value.to_string_lossy().starts_with('-'))
            .ok_or_else(|| format!("{flag} needs {what}"))?;
        if place.replace(PathBuf::from(value)).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    Ok(Cli::Serve { config, state })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<OsString> {
        list.iter().map(OsString::from).collect()
    }

    #[test]
    fn nothing_given_serves_with_the_default_places() {
        assert_eq!(
            parse(&args(&[])),
            Ok(Cli::Serve {
                config: None,
                state: None
            })
        );
    }

    #[test]
    fn the_settings_file_and_the_state_directory_are_given_in_either_order() {
        let both = Cli::Serve {
            config: Some("c.yaml".into()),
            state: Some("s".into()),
        };
        assert_eq!(
            parse(&args(&["--config", "c.yaml", "--state", "s"])),
            Ok(both)
        );
        let both = Cli::Serve {
            config: Some("c.yaml".into()),
            state: Some("s".into()),
        };
        assert_eq!(
            parse(&args(&["--state", "s", "--config", "c.yaml"])),
            Ok(both)
        );
        assert_eq!(
            parse(&args(&["--state", "s"])),
            Ok(Cli::Serve {
                config: None,
                state: Some("s".into())
            })
        );
    }

    #[test]
    fn version_and_help_are_their_own_commands() {
        assert_eq!(parse(&args(&["--version"])), Ok(Cli::Version));
        assert_eq!(parse(&args(&["-V"])), Ok(Cli::Version));
        assert_eq!(parse(&args(&["--help"])), Ok(Cli::Help));
        assert_eq!(parse(&args(&["-h"])), Ok(Cli::Help));
    }

    #[test]
    fn anything_else_is_refused_with_what_was_wrong() {
        for (bad, said) in [
            (&["--config"][..], "--config"),
            (&["--state"], "--state"),
            (&["--config", "--state", "s"], "--config"),
            (&["--config", "a", "--config", "b"], "twice"),
            (&["--state", "a", "--state", "b"], "twice"),
            (&["c.yaml"], "c.yaml"),
            (&["--port", "5020"], "--port"),
            (&["--version", "--state", "s"], "--version"),
        ] {
            let error = parse(&args(bad)).expect_err(&format!("{bad:?} was taken"));
            assert!(error.contains(said), "{bad:?}: {error}");
        }
    }
}
