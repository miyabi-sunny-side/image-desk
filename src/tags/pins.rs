//! The pins of the tag dictionary (`tags.yaml`): where each source is fetched from, with its
//! SHA-256 and size, and which groups of tags are restricted.
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use std::{collections::BTreeMap, path::Path};

use super::restricted::Limits;
use super::sources::Named;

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
    /// A slot where this share or more of the general tags a group holds are restricted shows
    /// only the general tags of the groups `cleared` for it.
    pub strict_share: f64,
    /// By slot, the groups whose general tags a strict slot shows.
    #[serde(default)]
    pub cleared: BTreeMap<String, Vec<String>>,
    /// A part of names (a word between underscores) is restricted when this share or more of
    /// the general tags whose name holds it are restricted...
    pub part_share: f64,
    /// ...and this many general tags or more hold it.
    pub part_fewest: u32,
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
    /// The groups these pins name.
    #[must_use]
    pub fn named(&self) -> Named {
        Named {
            restricted: self.restricted.clone(),
            cleared: self.cleared.clone(),
        }
    }

    /// The shares that tell how a slot is judged.
    #[must_use]
    pub fn limits(&self) -> Limits {
        Limits {
            clear: self.restricted_share,
            strict: self.strict_share,
            part: self.part_share,
            part_fewest: self.part_fewest,
        }
    }

    /// The version of the dictionary these pins make: it changes with a file pinned, with the
    /// groups named and the shares that judge the slots, and with the form of the dictionary,
    /// and not with the comments.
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
        // the rule of the strict slots, and the groups that place no tag
        whole.update(self.strict_share.to_le_bytes());
        for (slot, groups) in &self.cleared {
            whole.update(format!("\x01{slot}"));
            for group in groups {
                whole.update(format!("\0{group}"));
            }
        }
        // the rule of the parts of names
        whole.update(self.part_share.to_le_bytes());
        whole.update(self.part_fewest.to_le_bytes());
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
    let empty = |groups: &[String]| groups.iter().any(|group| group.trim().is_empty());
    if empty(&pins.restricted) {
        return Err("restricted: a group is empty".to_owned());
    }
    if let Some((slot, _)) = pins
        .cleared
        .iter()
        .find(|(slot, groups)| slot.trim().is_empty() || empty(groups))
    {
        return Err(format!("cleared: {slot:?} names an empty slot or group"));
    }
    if pins.part_fewest == 0 {
        return Err("part_fewest: a part is held by one tag at least".to_owned());
    }
    for (name, share) in [
        ("restricted_share", pins.restricted_share),
        ("strict_share", pins.strict_share),
        ("part_share", pins.part_share),
    ] {
        if !(0.0..=1.0).contains(&share) {
            return Err(format!("{name}: {share} is not a share from 0 to 1"));
        }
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
            "sources:\n{}{}{}{}restricted: {restricted}\nrestricted_share: 0.05\nstrict_share: 0.35\npart_share: 0.5\npart_fewest: 5\n",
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
        assert!(pins.strict_share > pins.restricted_share);
        assert!(
            pins.cleared.contains_key("appearance:anatomy"),
            "the body shows the groups cleared for it"
        );
        assert!(pins.named().restricted.len() == pins.restricted.len());
        assert_eq!(
            pins.categories.first().map(String::as_str),
            Some("appearance")
        );
    }

    #[test]
    fn made_up_pins_are_read() {
        let read = parse(&pins("[tag_group:one, tag_group:two > Part]")).unwrap();
        assert_eq!(read.sources.groups.url, "https://example.com/groups");
        assert_eq!(read.sources.readings.home, None);
        assert_eq!(read.restricted, ["tag_group:one", "tag_group:two > Part"]);
        assert!(read.categories.is_empty());
        assert!(read.cleared.is_empty());
        assert_eq!(
            read.limits(),
            Limits {
                clear: 0.05,
                strict: 0.35,
                part: 0.5,
                part_fewest: 5
            }
        );
        let more = format!(
            "{}cleared:\n  pose:posture: [tag_group:three, tag_group:four > Calm]\n",
            pins("[tag_group:one]")
        );
        let named = parse(&more).unwrap().named();
        assert_eq!(
            named.cleared["pose:posture"],
            ["tag_group:three", "tag_group:four > Calm"]
        );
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
        let mut seen = vec![one.version(), other_share.version()];
        // each a line of the pins changed, or lines added
        for (from, to) in [
            ("strict_share: 0.35", "strict_share: 0.4"),
            ("part_share: 0.5", "part_share: 0.6"),
            ("part_fewest: 5", "part_fewest: 6"),
            ("", "cleared:\n  pose:posture: [tag_group:three]\n"),
            ("", "cleared:\n  pose:gesture: [tag_group:three]\n"),
        ] {
            let base = pins("[tag_group:one]");
            let text = if from.is_empty() {
                format!("{base}{to}")
            } else {
                base.replace(from, to)
            };
            let version = parse(&text).unwrap().version();
            assert!(!seen.contains(&version), "{to:?}");
            seen.push(version);
        }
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
        for name in ["restricted_share", "strict_share", "part_share"] {
            let set = pins("[tag_group:one]");
            let line = set
                .lines()
                .find(|line| line.starts_with(name))
                .unwrap()
                .to_owned();
            let pinned = |share: &str| parse(&set.replace(&line, share));
            assert!(pinned(&format!("{name}: 0")).is_ok());
            assert!(pinned(&format!("{name}: 1")).is_ok());
            for wrong in ["-0.1", "1.5", ".nan"] {
                let wrong = format!("{name}: {wrong}");
                let error = pinned(&wrong).expect_err(&wrong);
                assert!(error.contains(name), "{wrong:?}: {error}");
            }
            let error = pinned("").expect_err(name);
            assert!(error.contains(name), "missing: {error}");
        }
    }

    #[test]
    fn an_empty_group_or_slot_is_refused_by_its_list() {
        for (more, told) in [
            ("cleared:\n  pose:posture: [\" \"]\n", "cleared"),
            ("cleared:\n  \"\": [tag_group:three]\n", "cleared"),
        ] {
            let error = parse(&format!("{}{more}", pins("[tag_group:one]"))).expect_err(more);
            assert!(error.contains(told), "{more:?}: {error}");
        }
        let none = pins("[tag_group:one]").replace("part_fewest: 5", "part_fewest: 0");
        let error = parse(&none).unwrap_err();
        assert!(error.contains("part_fewest"), "{error}");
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
