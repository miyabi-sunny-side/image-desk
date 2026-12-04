//! Reading the sources of the dictionary and joining them into its tags. A record that cannot
//! be read is told by its line, never by what it says.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
};

use super::restricted::{self, Facts, Held, Kind, Limits};
use super::text::is_japanese;

/// How many Japanese names of a tag are kept: the first is its name, the others are looked up
/// as well.
const JA_NAMES: usize = 5;

/// A tag of the taxonomy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub name: String,
    pub kind: Kind,
    /// `category:subcategory`.
    pub slot: String,
    pub posts: i64,
    pub aliases: Vec<String>,
}

/// What the translations tell of a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Translated {
    /// Danbooru's type, when it is one of those the dictionary has.
    pub kind: Option<Kind>,
    pub posts: i64,
    /// The aliases in English.
    pub aliases: Vec<String>,
    /// The Japanese names, the first the best.
    pub ja: Vec<String>,
}

/// The groups `tags.yaml` names, each the slug of a page of the groups, or the slug and a
/// section path (`slug > Section > Sub`) for that section and those under it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Named {
    /// Their tags are restricted.
    pub restricted: Vec<String>,
    /// By slot, the groups whose general tags a strict slot shows.
    pub cleared: BTreeMap<String, Vec<String>>,
}

/// The tags of the restricted groups, those the other groups place, and, by slot, those of the
/// groups cleared for it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Grouped {
    pub restricted: HashSet<String>,
    pub others: HashSet<String>,
    pub cleared: HashMap<String, HashSet<String>>,
}

/// A tag of the dictionary, as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    pub slot: String,
    pub posts: i64,
    pub aliases: Vec<String>,
    pub ja: Option<String>,
    pub ja_more: Vec<String>,
    /// The readings of `ja`, in hiragana, the one shown first.
    pub readings: Vec<String>,
    /// Kept out of sight while the restricted categories are off.
    pub hidden: bool,
}

/// The tags of the taxonomy (CSV with a header).
///
/// # Errors
///
/// Tells the line of a record that cannot be read, or the column that is missing.
pub fn taxonomy(reader: impl Read) -> Result<Vec<Listed>, String> {
    let mut csv = csv::ReaderBuilder::new()
        .has_headers(true)
        .from_reader(reader);
    let headers = csv.headers().map_err(|error| error.to_string())?.clone();
    let column = |name: &str| {
        headers
            .iter()
            .position(|header| header == name)
            .ok_or_else(|| format!("the column {name} is missing"))
    };
    let (name, kind, slot, posts, aliases) = (
        column("tag")?,
        column("danbooru_category")?,
        column("slot")?,
        column("post_count")?,
        column("aliases")?,
    );
    let mut listed = Vec::new();
    for record in csv.records() {
        let record = record.map_err(|error| error.to_string())?;
        let line = record.position().map_or(0, csv::Position::line);
        let field = |at: usize| record.get(at).unwrap_or_default().trim();
        let told = |what: &str| format!("line {line}: {what}");
        let tag = field(name);
        if tag.is_empty() {
            return Err(told("the tag is empty"));
        }
        let kind = match field(kind) {
            "general" => Kind::General,
            "character" => Kind::Character,
            "copyright" => Kind::Copyright,
            "artist" => Kind::Artist,
            "meta" => Kind::Meta,
            _ => return Err(told("the type is none Danbooru has")),
        };
        let slot = match field(slot) {
            "" => UNCLASSIFIED.to_owned(),
            slot => slot.to_owned(),
        };
        let posts = count(field(posts)).ok_or_else(|| told("the post count is no number"))?;
        listed.push(Listed {
            name: tag.to_owned(),
            kind,
            slot,
            posts,
            aliases: split(field(aliases)),
        });
    }
    Ok(listed)
}

/// The slot of a tag that has none.
pub const UNCLASSIFIED: &str = "other:unclassified";

/// The slot of an artist.
const ARTIST: &str = "other:artist";

/// A post count: empty is none.
fn count(text: &str) -> Option<i64> {
    if text.is_empty() {
        return Some(0);
    }
    text.parse().ok().filter(|count: &i64| *count >= 0)
}

/// The names of a list joined by commas.
fn split(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The translations (CSV without a header), by tag.
///
/// # Errors
///
/// Tells the line of a record that cannot be read.
pub fn translations(reader: impl Read) -> Result<HashMap<String, Translated>, String> {
    let mut csv = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(reader);
    let mut translated = HashMap::new();
    for record in csv.records() {
        let record = record.map_err(|error| error.to_string())?;
        let line = record.position().map_or(0, csv::Position::line);
        let field = |at: usize| record.get(at).unwrap_or_default().trim();
        let tag = field(0);
        if tag.is_empty() {
            continue;
        }
        let kind = match field(1) {
            "0" => Some(Kind::General),
            "1" => Some(Kind::Artist),
            "3" => Some(Kind::Copyright),
            "4" => Some(Kind::Character),
            "5" => Some(Kind::Meta),
            _ => None,
        };
        let posts =
            count(field(2)).ok_or_else(|| format!("line {line}: the post count is no number"))?;
        let (ja, aliases): (Vec<String>, Vec<String>) = split(field(3))
            .into_iter()
            .partition(|name| is_japanese(name));
        translated.insert(
            tag.to_owned(),
            Translated {
                kind,
                posts,
                aliases,
                ja,
            },
        );
    }
    Ok(translated)
}

/// What a group `tags.yaml` names does.
#[derive(Debug, Clone, Copy)]
enum Role<'a> {
    Restricted,
    /// Cleared for the slot.
    Cleared(&'a str),
}

impl Role<'_> {
    /// The group `key` as it is told.
    fn told(self, key: &str) -> String {
        match self {
            Role::Restricted => format!("the restricted group {key:?}"),
            Role::Cleared(slot) => format!("the group {key:?} cleared for {slot}"),
        }
    }
}

/// The tags of the groups (JSON), told apart by the groups `named`: a restricted group holds a
/// tag or another group places it, and the groups cleared for a slot hold it.
///
/// # Errors
///
/// When the groups cannot be read, or a group named is not among them.
pub fn groups(reader: impl Read, named: &Named) -> Result<Grouped, String> {
    let groups: Groups = serde_json::from_reader(reader).map_err(|error| error.to_string())?;
    // each group named: what it does, its key, the slug of its page and its section's path
    let keys: Vec<(Role, &str, &str, Vec<&str>)> = named
        .restricted
        .iter()
        .map(|key| (Role::Restricted, key))
        .chain(
            named
                .cleared
                .iter()
                .flat_map(|(slot, keys)| keys.iter().map(move |key| (Role::Cleared(slot), key))),
        )
        .map(|(role, key)| {
            let mut parts = key.split(" > ").map(str::trim);
            let slug = parts.next().unwrap_or_default();
            (role, key.as_str(), slug, parts.collect())
        })
        .collect();
    let mut found = vec![false; keys.len()];
    let mut grouped = Grouped::default();
    for page in &groups.pages {
        let mut sections: Vec<&Section> = page.sections.iter().collect();
        while let Some(section) = sections.pop() {
            sections.extend(section.children.iter());
            // the path names the page first
            let path: Vec<&str> = section
                .path
                .iter()
                .skip(1)
                .map(|part| part.trim())
                .collect();
            let mut restricted = false;
            let mut cleared: Vec<&str> = Vec::new();
            for (at, (role, _, slug, under)) in keys.iter().enumerate() {
                if *slug == page.slug && path.starts_with(under) {
                    found[at] = true;
                    match role {
                        Role::Restricted => restricted = true,
                        Role::Cleared(slot) => cleared.push(slot),
                    }
                }
            }
            let tags = section.tags.iter().map(|tag| tag.canonical_name.clone());
            if restricted {
                grouped.restricted.extend(tags);
                continue;
            }
            for slot in cleared {
                grouped
                    .cleared
                    .entry(slot.to_owned())
                    .or_default()
                    .extend(tags.clone());
            }
            grouped.others.extend(tags);
        }
    }
    if let Some(at) = found.iter().position(|found| !found) {
        let (role, key, ..) = &keys[at];
        return Err(format!("{} is not among the groups", role.told(key)));
    }
    Ok(grouped)
}

#[derive(Deserialize)]
struct Groups {
    pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Page {
    slug: String,
    sections: Vec<Section>,
}

#[derive(Deserialize)]
struct Section {
    path: Vec<String>,
    tags: Vec<GroupTag>,
    #[serde(default)]
    children: Vec<Section>,
}

#[derive(Deserialize)]
struct GroupTag {
    canonical_name: String,
}

/// What the groups tell of the tag `name` with its `aliases`, of `kind` and in `slot`: the
/// shares of its slot are not looked at yet.
fn facts(grouped: &Grouped, name: &str, aliases: &[String], kind: Kind, slot: &str) -> Facts {
    let all = || std::iter::once(name).chain(aliases.iter().map(String::as_str));
    let held = if all().any(|name| grouped.restricted.contains(name)) {
        Held::Restricted
    } else if all().any(|name| grouped.others.contains(name)) {
        Held::Placed
    } else {
        Held::Unplaced
    };
    Facts {
        held,
        kind,
        cleared: grouped
            .cleared
            .get(slot)
            .is_some_and(|cleared| all().any(|name| cleared.contains(name))),
        slot: restricted::Slot::default(),
        marked: false,
    }
}

/// What the slot of a tag and the parts of its name tell of it, which the tags `listed` (and
/// what the groups tell of each, `found`) and the `limits` decide: given its facts, its slot and
/// its name, its whole facts.
fn judge(
    listed: &[Listed],
    found: &[Facts],
    limits: Limits,
) -> impl Fn(Facts, &str, &str) -> Facts + use<> {
    let shares = restricted::shares(
        listed
            .iter()
            .zip(found)
            .map(|(tag, facts)| (tag.slot.as_str(), *facts)),
    );
    let marked = restricted::marked(
        listed
            .iter()
            .zip(found)
            .map(|(tag, facts)| (tag.name.as_str(), *facts)),
        limits,
    );
    move |facts: Facts, slot: &str, name: &str| Facts {
        slot: restricted::judged(slot, &shares, limits),
        marked: !restricted::parts(name).is_disjoint(&marked),
        ..facts
    }
}

/// The tags of the dictionary: those `listed` with what the `translated` and the `grouped` tell
/// of them by their name or an alias, and the artists of the translations, which the taxonomy
/// leaves out. `read` reads a Japanese name. How a slot is judged by the share of its general
/// tags a group holds that are restricted, the `limits` say (see [`restricted`]). The most used
/// first.
#[must_use]
pub fn merge<S: std::hash::BuildHasher>(
    listed: Vec<Listed>,
    translated: &HashMap<String, Translated, S>,
    grouped: &Grouped,
    limits: Limits,
    mut read: impl FnMut(&str) -> Vec<String>,
) -> Vec<Entry> {
    let mut readings: HashMap<String, Vec<String>> = HashMap::new();
    let mut names = |translation: Option<&Translated>| {
        let mut ja: Vec<String> = Vec::new();
        for name in translation
            .map(|translation| translation.ja.as_slice())
            .unwrap_or_default()
        {
            if !ja.contains(name) && ja.len() < JA_NAMES {
                ja.push(name.clone());
            }
        }
        let first = (!ja.is_empty()).then(|| ja.remove(0));
        let read = first.as_ref().map_or_else(Vec::new, |first| {
            readings
                .entry(first.clone())
                .or_insert_with(|| read(first))
                .clone()
        });
        (first, ja, read)
    };
    let found: Vec<Facts> = listed
        .iter()
        .map(|tag| facts(grouped, &tag.name, &tag.aliases, tag.kind, &tag.slot))
        .collect();
    let of_slot = judge(&listed, &found, limits);
    let known: HashSet<&str> = listed
        .iter()
        .flat_map(|tag| std::iter::once(&tag.name).chain(&tag.aliases))
        .map(String::as_str)
        .collect();
    let mut artists: Vec<Entry> = translated
        .iter()
        .filter(|(name, translation)| {
            translation.kind == Some(Kind::Artist) && !known.contains(name.as_str())
        })
        .map(|(name, translation)| {
            let (ja, ja_more, readings) = names(Some(translation));
            Entry {
                name: name.clone(),
                kind: Kind::Artist,
                slot: ARTIST.to_owned(),
                posts: translation.posts,
                aliases: translation.aliases.clone(),
                ja,
                ja_more,
                readings,
                hidden: restricted::hidden(of_slot(
                    facts(grouped, name, &translation.aliases, Kind::Artist, ARTIST),
                    ARTIST,
                    name,
                )),
            }
        })
        .collect();
    let mut entries: Vec<Entry> = listed
        .into_iter()
        .zip(found)
        .map(|(tag, facts)| {
            let translation = translated
                .get(&tag.name)
                .or_else(|| tag.aliases.iter().find_map(|alias| translated.get(alias)));
            let (ja, ja_more, readings) = names(translation);
            let hidden = restricted::hidden(of_slot(facts, &tag.slot, &tag.name));
            Entry {
                name: tag.name,
                kind: tag.kind,
                slot: tag.slot,
                posts: tag.posts,
                aliases: tag.aliases,
                ja,
                ja_more,
                readings,
                hidden,
            }
        })
        .collect();
    entries.append(&mut artists);
    entries.sort_by(|one, other| {
        other
            .posts
            .cmp(&one.posts)
            .then_with(|| one.name.cmp(&other.name))
    });
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAXONOMY: &str = "\
tag,danbooru_category,category,subcategory,slot,confidence,status,post_count,aliases
red_hair,general,appearance,hair,appearance:hair,1,approved,700,\"redhead,/redh\"
lighthouse,general,scenery,setting,scenery:setting,0.9,approved,50,
sample_restricted,general,pose,posture,pose:posture,1,approved,300,
sample_hero,character,other,character,other:character,1,approved,90,
old_lantern,general,scenery,props,scenery:props,1,approved,20,new_lantern
unsorted_thing,general,other,unclassified,other:unclassified,0.5,needs_review,5,
";

    const TRANSLATIONS: &str = "\
red_hair,0,650,\"/redh,redhair, 赤髪, レッドヘア\"
lighthouse,0,40,\"lighthouses, 灯台\"
new_lantern,0,25,\"lanterns, ランタン\"
sample_painter,1,80,\"painter_alias, 見本画家\"
sample_hero,4,85,
";

    const GROUPS: &str = r#"{"source": {}, "pages": [
  {"title": "Hair Color", "kind": "tag_group", "slug": "tag_group:hair_color", "url": "", "sections": [
    {"title": "Colors", "path": ["Hair Color", "Colors"], "tags": [
      {"label": "red hair", "canonical_name": "red_hair", "url": "", "notes": null, "source": "wiki"}
    ], "children": []}
  ]},
  {"title": "Postures", "kind": "tag_group", "slug": "tag_group:postures", "url": "", "sections": [
    {"title": "Common", "path": ["Postures", "Common"], "tags": [
      {"label": "lighthouse", "canonical_name": "lighthouse", "url": "", "notes": null, "source": "wiki"}
    ], "children": [
      {"title": "Kept", "path": ["Postures", "Common", "Kept"], "tags": [
        {"label": "sample", "canonical_name": "sample_restricted", "url": "", "notes": null, "source": "implication", "implied_via": "x"}
      ], "children": []}
    ]}
  ]},
  {"title": "Lights", "kind": "list", "slug": "list_of_lights", "url": "", "sections": [
    {"title": "Lamps", "path": ["Lights", "Lamps"], "tags": [
      {"label": "lantern", "canonical_name": "new_lantern", "url": "", "notes": null, "source": "wiki"}
    ], "children": []}
  ]}
]}"#;

    fn strings(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    /// The groups named with `keys` as the restricted ones.
    fn restricted(keys: &[&str]) -> Named {
        Named {
            restricted: strings(keys),
            ..Named::default()
        }
    }

    /// The limits with `clear` as the share below which a slot is clear, no slot strict
    /// unless all its tags a group holds are restricted, and no part of names restricted.
    fn limits(clear: f64) -> Limits {
        Limits {
            clear,
            strict: 1.0,
            part: 1.0,
            part_fewest: u32::MAX,
        }
    }

    #[test]
    fn the_taxonomy_gives_each_tag_its_type_slot_posts_and_aliases() {
        let listed = taxonomy(TAXONOMY.as_bytes()).unwrap();
        assert_eq!(listed.len(), 6);
        assert_eq!(
            listed[0],
            Listed {
                name: "red_hair".into(),
                kind: Kind::General,
                slot: "appearance:hair".into(),
                posts: 700,
                aliases: vec!["redhead".into(), "/redh".into()],
            }
        );
        assert_eq!(listed[1].aliases, Vec::<String>::new());
        assert_eq!(listed[3].kind, Kind::Character);
    }

    #[test]
    fn a_taxonomy_record_that_cannot_be_read_is_told_by_its_line_alone() {
        let broken = TAXONOMY.replace("lighthouse,general,", "lighthouse,unknown_type,");
        let error = taxonomy(broken.as_bytes()).unwrap_err();
        assert!(error.contains("line 3"), "{error}");
        assert!(
            !error.contains("lighthouse"),
            "the record is not told: {error}"
        );
        let broken = TAXONOMY.replace(",700,", ",many,");
        assert!(taxonomy(broken.as_bytes()).unwrap_err().contains("line 2"));
        let error = taxonomy("tag,slot\nx,y\n".as_bytes()).unwrap_err();
        assert!(error.contains("danbooru_category"), "{error}");
    }

    #[test]
    fn the_translations_split_the_japanese_names_from_the_aliases() {
        let translated = translations(TRANSLATIONS.as_bytes()).unwrap();
        let red = &translated["red_hair"];
        assert_eq!(red.kind, Some(Kind::General));
        assert_eq!(red.posts, 650);
        assert_eq!(red.aliases, ["/redh", "redhair"]);
        assert_eq!(red.ja, ["赤髪", "レッドヘア"]);
        assert_eq!(translated["sample_painter"].kind, Some(Kind::Artist));
        assert!(translated["sample_hero"].ja.is_empty());
    }

    #[test]
    fn a_translation_that_cannot_be_read_is_told_by_its_line() {
        let error = translations("red_hair,0,650,a\nlighthouse,0,lots,\n".as_bytes()).unwrap_err();
        assert!(error.contains("line 2"), "{error}");
        assert!(!error.contains("lighthouse"), "{error}");
    }

    #[test]
    fn the_tags_of_a_restricted_page_or_section_and_those_under_it_are_restricted() {
        let grouped = groups(
            GROUPS.as_bytes(),
            &restricted(&["tag_group:postures > Common > Kept"]),
        )
        .unwrap();
        assert_eq!(
            grouped.restricted,
            HashSet::from(["sample_restricted".to_owned()])
        );
        assert_eq!(
            grouped.others,
            HashSet::from([
                "red_hair".to_owned(),
                "lighthouse".to_owned(),
                "new_lantern".to_owned()
            ])
        );
        let grouped = groups(GROUPS.as_bytes(), &restricted(&["tag_group:postures"])).unwrap();
        assert_eq!(
            grouped.restricted,
            HashSet::from(["sample_restricted".to_owned(), "lighthouse".to_owned()])
        );
        let grouped = groups(
            GROUPS.as_bytes(),
            &restricted(&["tag_group:postures > Common"]),
        )
        .unwrap();
        assert_eq!(
            grouped.restricted.len(),
            2,
            "a section holds the sections under it"
        );
    }

    #[test]
    fn a_restricted_group_the_groups_do_not_have_is_refused() {
        for key in [
            "tag_group:missing",
            "tag_group:postures > Missing",
            "tag_group:postures > Kept",
        ] {
            let error = groups(GROUPS.as_bytes(), &restricted(&[key])).unwrap_err();
            assert!(error.contains(key), "{key}: {error}");
        }
        assert!(groups("{\"pages\": [}".as_bytes(), &Named::default()).is_err());
    }

    #[test]
    fn the_groups_cleared_for_a_slot_hold_their_tags_for_it() {
        let named = Named {
            restricted: strings(&["tag_group:postures > Common > Kept"]),
            cleared: BTreeMap::from([
                (
                    "scenery:setting".to_owned(),
                    strings(&["tag_group:postures > Common"]),
                ),
                ("scenery:props".to_owned(), strings(&["list_of_lights"])),
            ]),
        };
        let grouped = groups(GROUPS.as_bytes(), &named).unwrap();
        assert_eq!(
            grouped.cleared["scenery:setting"],
            HashSet::from(["lighthouse".to_owned()]),
            "not the restricted section under it"
        );
        assert_eq!(
            grouped.cleared["scenery:props"],
            HashSet::from(["new_lantern".to_owned()])
        );
        assert!(grouped.others.contains("new_lantern"), "they place it too");
    }

    #[test]
    fn a_cleared_group_the_groups_do_not_have_is_refused() {
        let named = Named {
            cleared: BTreeMap::from([(
                "scenery:props".to_owned(),
                strings(&["tag_group:postures > Lamps"]),
            )]),
            ..Named::default()
        };
        let error = groups(GROUPS.as_bytes(), &named).unwrap_err();
        assert!(
            error.contains("tag_group:postures > Lamps") && error.contains("scenery:props"),
            "{error}"
        );
    }

    fn merged() -> Vec<Entry> {
        let grouped = groups(
            GROUPS.as_bytes(),
            &restricted(&["tag_group:postures > Common > Kept"]),
        )
        .unwrap();
        merge(
            taxonomy(TAXONOMY.as_bytes()).unwrap(),
            &translations(TRANSLATIONS.as_bytes()).unwrap(),
            &grouped,
            limits(0.2),
            |ja| vec![format!("reading of {ja}")],
        )
    }

    fn entry<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
        entries
            .iter()
            .find(|entry| entry.name == name)
            .unwrap_or_else(|| panic!("no {name}"))
    }

    #[test]
    fn a_tag_takes_its_japanese_names_and_their_reading_by_its_name_or_an_alias() {
        let entries = merged();
        let red = entry(&entries, "red_hair");
        assert_eq!(red.ja.as_deref(), Some("赤髪"));
        assert_eq!(red.ja_more, ["レッドヘア"]);
        assert_eq!(red.readings, ["reading of 赤髪"]);
        assert_eq!(red.posts, 700, "the taxonomy's count");
        assert_eq!(red.aliases, ["redhead", "/redh"], "the taxonomy's aliases");
        let lantern = entry(&entries, "old_lantern");
        assert_eq!(lantern.ja.as_deref(), Some("ランタン"), "by its alias");
        let hero = entry(&entries, "sample_hero");
        assert_eq!((hero.ja.as_deref(), hero.readings.len()), (None, 0));
    }

    #[test]
    fn the_artists_of_the_translations_join_the_taxonomy() {
        let entries = merged();
        let painter = entry(&entries, "sample_painter");
        assert_eq!(painter.kind, Kind::Artist);
        assert_eq!(painter.slot, "other:artist");
        assert_eq!(painter.posts, 80);
        assert_eq!(painter.aliases, ["painter_alias"]);
        assert_eq!(painter.ja.as_deref(), Some("見本画家"));
        assert!(!painter.hidden, "an artist is told by its type");
        assert_eq!(entries.len(), 7);
    }

    #[test]
    fn a_tag_is_hidden_as_the_rule_of_the_restricted_categories_says() {
        let entries = merged();
        let hidden: Vec<&str> = entries
            .iter()
            .filter(|entry| entry.hidden)
            .map(|entry| entry.name.as_str())
            .collect();
        // restricted, and a general tag no group holds; the lantern is held by its new name
        assert_eq!(hidden, ["sample_restricted", "unsorted_thing"]);
        let expected = restricted::hidden(Facts {
            held: Held::Unplaced,
            kind: Kind::Character,
            cleared: false,
            slot: restricted::Slot::Mixed,
            marked: false,
        });
        assert_eq!(entry(&entries, "sample_hero").hidden, expected);
    }

    fn general(name: &str, slot: &str) -> Listed {
        Listed {
            name: name.into(),
            kind: Kind::General,
            slot: slot.into(),
            posts: 1,
            aliases: Vec::new(),
        }
    }

    #[test]
    fn a_general_tag_no_group_holds_is_shown_when_its_slot_holds_few_restricted_tags() {
        let mut listed = Vec::new();
        let mut grouped = Grouped::default();
        // 20 grouped tags of each slot: none restricted of the scenery, 5 of the postures
        for n in 0..20 {
            listed.push(general(&format!("scenery_{n}"), "scenery:setting"));
            grouped.others.insert(format!("scenery_{n}"));
            listed.push(general(&format!("posture_{n}"), "pose:posture"));
            let held = if n < 5 {
                &mut grouped.restricted
            } else {
                &mut grouped.others
            };
            held.insert(format!("posture_{n}"));
        }
        listed.push(general("unsorted_view", "scenery:setting"));
        listed.push(general("unsorted_posture", "pose:posture"));
        listed.push(general("unsorted_thing", UNCLASSIFIED));
        let entries = merge(listed, &HashMap::new(), &grouped, limits(0.2), |_| {
            Vec::new()
        });
        assert!(
            !entry(&entries, "unsorted_view").hidden,
            "none of 20 restricted"
        );
        assert!(
            entry(&entries, "unsorted_posture").hidden,
            "5 of 20 restricted"
        );
        assert!(
            entry(&entries, "unsorted_thing").hidden,
            "the taxonomy could not place it"
        );
        let entries = merge(
            entries_listed(&entries),
            &HashMap::new(),
            &grouped,
            limits(0.3),
            |_| Vec::new(),
        );
        assert!(
            !entry(&entries, "unsorted_posture").hidden,
            "25% is below 30%"
        );
    }

    #[test]
    fn a_strict_slot_shows_the_general_tags_of_the_groups_cleared_for_it_alone() {
        let mut listed = Vec::new();
        let mut grouped = Grouped::default();
        // 20 general tags of the slot a group holds, 8 of them restricted: 40%
        for n in 0..20 {
            let name = format!("sample_{n}");
            listed.push(general(&name, "pose:posture"));
            let held = if n < 8 {
                &mut grouped.restricted
            } else {
                &mut grouped.others
            };
            held.insert(name);
        }
        listed.push(general("plain_view", "scenery:setting"));
        grouped.others.insert("plain_view".to_owned());
        grouped.cleared.insert(
            "pose:posture".to_owned(),
            HashSet::from(["sample_10".to_owned(), "sample_0".to_owned()]),
        );
        let shown = |strict: f64| -> Vec<String> {
            let limits = Limits {
                strict,
                ..limits(0.05)
            };
            merge(listed.clone(), &HashMap::new(), &grouped, limits, |_| {
                Vec::new()
            })
            .into_iter()
            .filter(|entry| !entry.hidden)
            .map(|entry| entry.name)
            .collect()
        };
        assert_eq!(
            shown(0.35),
            ["plain_view", "sample_10"],
            "cleared and not restricted"
        );
        assert_eq!(shown(0.5).len(), 13, "40% is below 50%");
    }

    #[test]
    fn a_tag_whose_name_holds_a_part_of_restricted_names_is_hidden() {
        let mut listed = vec![
            general("sample_restricted", "scenery:setting"),
            general("sample_restricted_thing", "scenery:setting"),
            general("sample_thing", "scenery:setting"),
        ];
        listed.push(Listed {
            kind: Kind::Character,
            ..general("sample_restricted_(hero)", "other:character")
        });
        let mut grouped = Grouped::default();
        grouped.restricted.insert("sample_restricted".to_owned());
        for name in ["sample_restricted_thing", "sample_thing"] {
            grouped.others.insert(name.to_owned());
        }
        let hidden = |part: f64| -> Vec<String> {
            let limits = Limits {
                part,
                part_fewest: 2,
                ..limits(0.05)
            };
            let mut hidden: Vec<String> =
                merge(listed.clone(), &HashMap::new(), &grouped, limits, |_| {
                    Vec::new()
                })
                .into_iter()
                .filter(|entry| entry.hidden)
                .map(|entry| entry.name)
                .collect();
            hidden.sort();
            hidden
        };
        // restricted: 1 of 2 general tags; sample: 1 of 3; thing: 0 of 2
        assert_eq!(
            hidden(0.5),
            [
                "sample_restricted",
                "sample_restricted_(hero)",
                "sample_restricted_thing"
            ]
        );
        assert_eq!(hidden(0.6), ["sample_restricted"]);
    }

    /// `entries` as the taxonomy lists them.
    fn entries_listed(entries: &[Entry]) -> Vec<Listed> {
        entries
            .iter()
            .map(|entry| Listed {
                name: entry.name.clone(),
                kind: entry.kind,
                slot: entry.slot.clone(),
                posts: entry.posts,
                aliases: entry.aliases.clone(),
            })
            .collect()
    }

    #[test]
    fn the_most_used_tags_come_first() {
        let names: Vec<String> = merged().into_iter().map(|entry| entry.name).collect();
        assert_eq!(
            names,
            [
                "red_hair",
                "sample_restricted",
                "sample_hero",
                "sample_painter",
                "lighthouse",
                "old_lantern",
                "unsorted_thing"
            ]
        );
    }

    #[test]
    fn many_japanese_names_are_cut_to_a_few() {
        let names: Vec<String> = (1..=8).map(|n| format!("名前{n}")).collect();
        let text = format!("lighthouse,0,40,\"{}\"\n", names.join(", "));
        let translated = translations(text.as_bytes()).unwrap();
        let entries = merge(
            taxonomy(TAXONOMY.as_bytes()).unwrap(),
            &translated,
            &Grouped::default(),
            limits(0.2),
            |_| Vec::new(),
        );
        let lighthouse = entry(&entries, "lighthouse");
        assert_eq!(lighthouse.ja.as_deref(), Some("名前1"));
        assert_eq!(lighthouse.ja_more.len(), JA_NAMES - 1);
    }
}
