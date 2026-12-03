//! The settings file: YAML. A file that is missing where the desk looks by default leaves the
//! defaults; a file named on the command line has to be there.
use serde::Deserialize;
use std::path::Path;

/// The settings of the desk. Every setting has a default, so an empty file is a whole one.
/// Settings it does not know are refused, so that a mistyped one is not silently left out.
#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {}

/// The settings `text` holds.
///
/// # Errors
///
/// Tells what in `text` is not a mapping of known settings.
pub fn parse(text: &str) -> Result<Config, String> {
    // a document with nothing in it is no value at all
    serde_norway::from_str::<Option<Config>>(text)
        .map(Option::unwrap_or_default)
        .map_err(|error| error.to_string())
}

/// The settings in the file at `path`. When it is missing, the defaults, unless the file was
/// `named` on the command line.
///
/// # Errors
///
/// Tells, with the path of the file, why it could not be read or what in it is wrong.
pub fn load(path: &Path, named: bool) -> Result<Config, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound && !named => {
            return Ok(Config::default());
        }
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    parse(&text).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_file_or_one_of_comments_holds_the_defaults() {
        for text in ["", "\n", "# nothing set yet\n", "---\n", "{}\n"] {
            assert_eq!(parse(text), Ok(Config::default()), "{text:?}");
        }
    }

    #[test]
    fn an_unknown_setting_is_refused_by_its_name() {
        let error = parse("comfyui_url: http://127.0.0.1:8188\n").unwrap_err();
        assert!(error.contains("comfyui_url"), "{error}");
    }

    #[test]
    fn what_is_not_a_mapping_of_settings_is_refused() {
        for text in ["just text\n", "- a\n- b\n", "key: [unclosed\n"] {
            assert!(parse(text).is_err(), "{text:?} was taken");
        }
    }

    #[test]
    fn a_missing_file_is_the_defaults_only_where_the_desk_looks_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("config.yaml");
        assert_eq!(load(&missing, false), Ok(Config::default()));
        let error = load(&missing, true).unwrap_err();
        assert!(error.contains(&missing.display().to_string()), "{error}");
    }

    #[test]
    fn a_mistake_in_the_file_is_told_with_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.yaml");
        std::fs::write(&file, "unknown: 1\n").unwrap();
        for named in [false, true] {
            let error = load(&file, named).unwrap_err();
            assert!(error.contains(&file.display().to_string()), "{error}");
            assert!(error.contains("unknown"), "{error}");
        }
        std::fs::write(&file, "# all defaults\n").unwrap();
        assert_eq!(load(&file, true), Ok(Config::default()));
    }

    #[test]
    fn a_settings_path_that_cannot_be_read_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        // a directory where the file should be
        for named in [false, true] {
            assert!(load(dir.path(), named).is_err(), "named: {named}");
        }
    }
}
