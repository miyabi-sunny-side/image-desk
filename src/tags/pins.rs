//! The pins of the tag dictionary (`tags.yaml`): where each source is fetched from, with its
//! SHA-256 and size, and which groups of tags are restricted.
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::path::Path;

/// The pins built into the server.
pub const BUILT_IN: &str = include_str!("../../tags.yaml");

/// The form of the dictionary this build writes and reads: a dictionary of another form is
/// made anew.
pub const FORMAT: u32 = 1;

/// The pins of the dictionary.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub sources: Sources,
    /// The restricted groups: a page slug of `groups`, or a slug and a section path.
    pub restricted: Vec<String>,
    /// A general tag no group holds is hidden when this share or more of the general tags of
    /// its slot that a group holds are restricted.
    pub restricted_share: f64,
    /// The order of the categories of the taxonomy.
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sources {
    pub taxonomy: Pin,
    pub translations: Pin,
    pub groups: Pin,
    pub readings: Pin,
}

/// A file pinned: where it is fetched from, its SHA-256 and its size, under what license it is
/// published, and the page that describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub license: String,
    #[serde(default)]
    pub home: Option<String>,
}

impl Sources {
    /// Each source with its name, in the order they are fetched.
    #[must_use]
    pub fn each(&self) -> [(&'static str, &Pin); 4] {
        [
            ("taxonomy", &self.taxonomy),
            ("translations", &self.translations),
            ("groups", &self.groups),
            ("readings", &self.readings),
        ]
    }
}

impl Pins {
    /// The version of the dictionary these pins make: it changes with a file pinned, with the
    /// restricted groups and the rule of the tags no group holds, and with the form of the
    /// dictionary, and not with the comments.
    #[must_use]
    pub fn version(&self) -> String {
        let mut whole = Sha256::new();
        whole.update(FORMAT.to_le_bytes());
        for (name, pin) in self.sources.each() {
            whole.update(format!("\0{name}\0{}\0{}", pin.sha256, pin.size));
        }
        for group in &self.restricted {
            whole.update(format!("\0{group}"));
        }
        // the rule of the tags no group holds
        whole.update(self.restricted_share.to_le_bytes());
        whole.update(super::restricted::FEWEST.to_le_bytes());
        let digest = whole.finalize();
        crate::fetch::hex(&digest[..8])
    }
}

/// The pins `text` holds.
///
/// # Errors
///
/// Tells what in `text` is no pin of the dictionary, naming the source or the setting.
pub fn parse(text: &str) -> Result<Pins, String> {
    let pins: Pins = serde_norway::from_str(text).map_err(|error| error.to_string())?;
    for (name, pin) in pins.sources.each() {
        if !crate::config::is_web(&pin.url) {
            return Err(format!(
                "sources.{name}.url: {:?} is not an http or https address",
                pin.url
            ));
        }
        if pin.sha256.len() != 64
            || !pin
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(format!(
                "sources.{name}.sha256: {:?} is not 64 lowercase hexadecimal digits",
                pin.sha256
            ));
        }
        if pin.size == 0 {
            return Err(format!("sources.{name}.size: a file pinned is not empty"));
        }
    }
    if pins.restricted.iter().any(|group| group.trim().is_empty()) {
        return Err("restricted: a group is empty".to_owned());
    }
    if !(0.0..=1.0).contains(&pins.restricted_share) {
        return Err(format!(
            "restricted_share: {} is not a share from 0 to 1",
            pins.restricted_share
        ));
    }
    Ok(pins)
}

/// The pins in the file at `path`.
///
/// # Errors
///
/// Tells, with the path, why the file cannot be read or what in it is wrong.
pub fn load(path: &Path) -> Result<Pins, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse(&text).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// Pins of four made-up sources, with `restricted` as the restricted groups.
    fn pins(restricted: &str) -> String {
        let source = |name: &str| {
            format!(
                "  {name}:\n    url: https://example.com/{name}\n    sha256: {SUM}\n    size: 10\n    license: MIT\n"
            )
        };
        format!(
            "sources:\n{}{}{}{}restricted: {restricted}\nrestricted_share: 0.05\n",
            source("taxonomy"),
            source("translations"),
            source("groups"),
            source("readings")
        )
    }

    #[test]
    fn the_built_in_pins_name_every_source_and_some_restricted_groups() {
        let pins = parse(BUILT_IN).unwrap();
        for (name, pin) in pins.sources.each() {
            assert!(pin.url.starts_with("https://"), "{name}");
            assert!(pin.size > 0, "{name}");
        }
        assert!(!pins.restricted.is_empty());
        assert_eq!(
            pins.categories.first().map(String::as_str),
            Some("appearance")
        );
    }

    #[test]
    fn made_up_pins_are_read() {
        let pins = parse(&pins("[tag_group:one, tag_group:two > Part]")).unwrap();
        assert_eq!(pins.sources.groups.url, "https://example.com/groups");
        assert_eq!(pins.sources.readings.home, None);
        assert_eq!(pins.restricted, ["tag_group:one", "tag_group:two > Part"]);
        assert!(pins.categories.is_empty());
    }

    #[test]
    fn the_version_follows_what_is_pinned_and_the_restricted_groups_alone() {
        let one = parse(&pins("[tag_group:one]")).unwrap();
        let commented = parse(&format!("# a note\n{}", pins("[tag_group:one]"))).unwrap();
        assert_eq!(one.version(), commented.version());
        assert_eq!(one.version().len(), 16);
        let other_group = parse(&pins("[tag_group:two]")).unwrap();
        assert_ne!(one.version(), other_group.version());
        let other_file =
            parse(&pins("[tag_group:one]").replacen("size: 10", "size: 11", 1)).unwrap();
        assert_ne!(one.version(), other_file.version());
        let other_share = parse(
            &pins("[tag_group:one]").replace("restricted_share: 0.05", "restricted_share: 0.2"),
        )
        .unwrap();
        assert_ne!(one.version(), other_share.version());
    }

    #[test]
    fn a_pin_that_cannot_be_fetched_or_checked_is_refused_by_its_source() {
        for (from, to, told) in [
            (
                "url: https://example.com/groups",
                "url: ftp://example.com/groups",
                "groups",
            ),
            (&format!("sha256: {SUM}"), "sha256: 0123", "taxonomy"),
            (
                &format!("sha256: {SUM}"),
                &format!("sha256: {}", SUM.to_uppercase()),
                "taxonomy",
            ),
            ("size: 10", "size: 0", "taxonomy"),
        ] {
            let text = pins("[tag_group:one]").replacen(from, to, 1);
            let error = parse(&text).expect_err(to);
            assert!(error.contains(told), "{to}: {error}");
        }
    }

    #[test]
    fn a_share_of_restricted_tags_is_from_none_to_all() {
        let pinned =
            |share: &str| parse(&pins("[tag_group:one]").replace("restricted_share: 0.05", share));
        assert!(pinned("restricted_share: 0").is_ok());
        assert!(pinned("restricted_share: 1").is_ok());
        for wrong in [
            "restricted_share: -0.1",
            "restricted_share: 1.5",
            "restricted_share: .nan",
            "",
        ] {
            let error = pinned(wrong).expect_err(wrong);
            assert!(error.contains("restricted_share"), "{wrong:?}: {error}");
        }
    }

    #[test]
    fn an_empty_restricted_group_or_an_unknown_setting_is_refused() {
        let error = parse(&pins("['']")).unwrap_err();
        assert!(error.contains("restricted"), "{error}");
        let error = parse(&format!("{}extra: 1\n", pins("[tag_group:one]"))).unwrap_err();
        assert!(error.contains("extra"), "{error}");
        assert!(parse("sources: {}\n").is_err(), "a source is missing");
    }

    #[test]
    fn a_file_of_pins_is_read_and_told_by_its_path_when_it_cannot_be() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("tags.yaml");
        std::fs::write(&file, pins("[tag_group:one]")).unwrap();
        assert_eq!(load(&file).unwrap().restricted, ["tag_group:one"]);
        let missing = dir.path().join("missing.yaml");
        let error = load(&missing).unwrap_err();
        assert!(error.contains(&missing.display().to_string()), "{error}");
    }
}
