//! Sources of a tag dictionary made up of a few harmless words, in the forms of the real ones:
//! the taxonomy, the translations, the groups (`sample_kept` is the restricted group, which
//! holds `sample_restricted`), and a dictionary of readings Lindera builds from a few words.
//! The groups hold enough tags of `scenery:setting`, none restricted, for its tags no group
//! holds (`unsorted_view`) to be shown; `unsorted_thing` is of no slot.
use image_desk::fetch::hex;
use sha2::{Digest as _, Sha256};
use std::{fmt::Write as _, io::Write as _, path::Path};

use crate::publisher::{Publisher, Route};

/// How many tags of `scenery:setting` besides the lighthouse the groups hold.
const SCENERY: usize = 20;

/// The taxonomy.
pub fn taxonomy() -> String {
    let mut text = TAXONOMY.to_owned();
    for n in 0..SCENERY {
        let _ = writeln!(
            text,
            "scenery_sample_{n},general,scenery,setting,scenery:setting,1,approved,1,"
        );
    }
    text.push_str("unsorted_view,general,scenery,setting,scenery:setting,0.9,approved,3,\n");
    text
}

/// The groups.
pub fn groups() -> String {
    let scenery: String = (0..SCENERY).fold(String::new(), |mut tags, n| {
        let _ = write!(
            tags,
            r#", {{"label": "sample", "canonical_name": "scenery_sample_{n}", "url": "", "notes": null, "source": "wiki"}}"#
        );
        tags
    });
    GROUPS.replace("SCENERY", &scenery)
}

const TAXONOMY: &str = "\
tag,danbooru_category,category,subcategory,slot,confidence,status,post_count,aliases
red_hair,general,appearance,hair,appearance:hair,1,approved,700,\"redhead,/redh\"
lighthouse,general,scenery,setting,scenery:setting,1,approved,500,
sample_restricted,general,pose,posture,pose:posture,1,approved,900,
sample_hero,character,other,character,other:character,1,approved,90,
unsorted_thing,general,other,unclassified,other:unclassified,0.5,needs_review,5,
";

pub const TRANSLATIONS: &str = "\
red_hair,0,650,\"/redh,redhair, 赤髪\"
lighthouse,0,40,\"lighthouses, 灯台\"
sample_restricted,0,30,\"見本\"
sample_painter,1,80,\"painter_alias, 見本画家\"
";

const GROUPS: &str = r#"{"source": {}, "pages": [
  {"title": "Hair", "kind": "tag_group", "slug": "tag_group:hair_color", "url": "", "sections": [
    {"title": "Colors", "path": ["Hair", "Colors"], "tags": [
      {"label": "red hair", "canonical_name": "red_hair", "url": "", "notes": null, "source": "wiki"}
    ], "children": []}
  ]},
  {"title": "Places", "kind": "tag_group", "slug": "tag_group:places", "url": "", "sections": [
    {"title": "Outdoors", "path": ["Places", "Outdoors"], "tags": [
      {"label": "lighthouse", "canonical_name": "lighthouse", "url": "", "notes": null, "source": "wiki"}SCENERY
    ], "children": []}
  ]},
  {"title": "Kept", "kind": "tag_group", "slug": "tag_group:sample_kept", "url": "", "sections": [
    {"title": "All", "path": ["Kept", "All"], "tags": [
      {"label": "sample", "canonical_name": "sample_restricted", "url": "", "notes": null, "source": "wiki"}
    ], "children": []}
  ]}
]}"#;

/// The words the dictionary of readings knows, with their readings.
const WORDS: &[(&str, &str)] = &[
    ("赤", "アカ"),
    ("髪", "カミ"),
    ("灯台", "トウダイ"),
    ("見本", "ミホン"),
    ("画家", "ガカ"),
];

/// A zip archive of a dictionary of readings, as Lindera builds it, made in `work`.
pub fn readings(work: &Path) -> Vec<u8> {
    use lindera::dictionary::{DictionaryBuilder, Metadata};
    let input = work.join("ipadic-source");
    let output = work.join("ipadic");
    std::fs::create_dir_all(&input).expect("a folder for the source of the dictionary");
    let write = |name: &str, text: &str| {
        std::fs::write(input.join(name), text).expect("the source of the dictionary");
    };
    write("matrix.def", "1 1\n0 0 0\n");
    write(
        "char.def",
        "DEFAULT 0 1 0\nKANJI 0 0 2\nHIRAGANA 0 1 2\nKATAKANA 1 1 2\n\
         0x3041..0x309F HIRAGANA\n0x30A1..0x30FF KATAKANA\n0x4E00..0x9FFF KANJI\n",
    );
    write(
        "unk.def",
        "DEFAULT,0,0,1000,名詞,一般,*,*,*,*,*\nKANJI,0,0,1000,名詞,一般,*,*,*,*,*\n\
         HIRAGANA,0,0,1000,名詞,一般,*,*,*,*,*\nKATAKANA,0,0,1000,名詞,一般,*,*,*,*,*\n",
    );
    let lexicon = WORDS
        .iter()
        .fold(String::new(), |mut lexicon, (word, read)| {
            let _ = writeln!(
                lexicon,
                "{word},0,0,100,名詞,一般,*,*,*,*,{word},{read},{read}"
            );
            lexicon
        });
    write("lex.csv", &lexicon);
    let metadata = Metadata::load(METADATA.as_bytes()).expect("the metadata of IPADIC");
    DictionaryBuilder::new(metadata)
        .build_dictionary(&input, &output)
        .expect("the dictionary of readings is built");
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for file in std::fs::read_dir(&output).expect("the dictionary built") {
        let file = file.expect("a file of the dictionary").path();
        let name = file.file_name().expect("a name").to_string_lossy();
        zip.start_file(format!("lindera-ipadic/{name}"), options)
            .expect("an entry of the archive");
        zip.write_all(&std::fs::read(&file).expect("a file of the dictionary"))
            .expect("the entry is written");
    }
    zip.finish().expect("the archive").into_inner()
}

/// The pins of `files` (name, path at the publisher, body) at `publisher`, the restricted
/// group being `sample_kept`.
pub fn pins(publisher: &Publisher, files: &[(&str, &str, &[u8])]) -> String {
    let mut text = String::from("sources:\n");
    for (name, path, body) in files {
        let _ = write!(
            text,
            "  {name}:\n    url: {}{path}\n    sha256: {}\n    size: {}\n    license: MIT\n",
            publisher.base,
            hex(&Sha256::digest(body)),
            body.len()
        );
    }
    text.push_str(
        "restricted: [tag_group:sample_kept]\nrestricted_share: 0.05\nstrict_share: 0.35\npart_share: 0.5\npart_fewest: 5\n",
    );
    text.push_str("categories: [appearance, scenery, pose, other]\n");
    text
}

/// A publisher of the four sources, with the pins of them.
pub fn publish(work: &Path) -> (Publisher, String) {
    let readings = readings(work);
    let files: Vec<(&str, &str, Vec<u8>)> = vec![
        ("taxonomy", "/taxonomy.csv", taxonomy().into_bytes()),
        (
            "translations",
            "/autocomplete.txt",
            TRANSLATIONS.as_bytes().to_vec(),
        ),
        ("groups", "/groups.json", groups().into_bytes()),
        ("readings", "/ipadic.zip", readings),
    ];
    let publisher = Publisher::start(
        files
            .iter()
            .map(|(_, path, body)| ((*path).to_owned(), Route::Body(body.clone())))
            .collect(),
    );
    let pinned: Vec<(&str, &str, &[u8])> = files
        .iter()
        .map(|(name, path, body)| (*name, *path, body.as_slice()))
        .collect();
    let pins = pins(&publisher, &pinned);
    (publisher, pins)
}

/// The metadata of Lindera's IPADIC.
const METADATA: &str = r#"{
  "format_version": 3,
  "name": "ipadic",
  "encoding": "UTF-8",
  "default_word_cost": -10000,
  "default_left_context_id": 0,
  "default_right_context_id": 0,
  "default_field_value": "*",
  "flexible_csv": true,
  "skip_invalid_cost_or_id": false,
  "dictionary_schema": {
    "fields": ["surface", "left_context_id", "right_context_id", "cost", "part_of_speech",
      "part_of_speech_subcategory_1", "part_of_speech_subcategory_2",
      "part_of_speech_subcategory_3", "conjugation_type", "conjugation_form", "base_form",
      "reading", "pronunciation"]
  },
  "user_dictionary_schema": {"fields": ["surface", "part_of_speech", "reading"]}
}"#;
