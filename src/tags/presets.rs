//! Built-in prompt presets imported on demand via `POST /api/sets/seed`.
use rusqlite::Connection;
use serde::Serialize;

use super::lookup::Refused;
use super::sets::{self, Category, Given};

/// Outcome of importing built-in presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Seeded {
    pub added: usize,
    pub skipped: usize,
}

struct Preset {
    label: &'static str,
    reading: &'static str,
    body: &'static str,
    category: Category,
}

const PRESETS: &[Preset] = &[
    Preset {
        label: "バストアップ",
        reading: "ばすとあっぷ",
        body: "upper body, looking at viewer",
        category: Category::Composition,
    },
    Preset {
        label: "全身立ち絵",
        reading: "ぜんしんたちえ",
        body: "full body, standing",
        category: Category::Composition,
    },
    Preset {
        label: "ローアングル",
        reading: "ろーあんぐる",
        body: "from below, dynamic angle",
        category: Category::Composition,
    },
    Preset {
        label: "ハイアングル",
        reading: "はいあんぐる",
        body: "from above",
        category: Category::Composition,
    },
    Preset {
        label: "クローズアップ",
        reading: "くろーずあっぷ",
        body: "close-up, portrait",
        category: Category::Composition,
    },
    Preset {
        label: "見返り",
        reading: "みかえり",
        body: "looking back, from behind",
        category: Category::Composition,
    },
    Preset {
        label: "ピースサイン",
        reading: "ぴーすさいん",
        body: "peace sign, smile",
        category: Category::Pose,
    },
    Preset {
        label: "座り",
        reading: "すわり",
        body: "sitting",
        category: Category::Pose,
    },
    Preset {
        label: "歩き",
        reading: "あるき",
        body: "walking",
        category: Category::Pose,
    },
    Preset {
        label: "振り向き",
        reading: "ふりむき",
        body: "turning around",
        category: Category::Pose,
    },
    Preset {
        label: "腕組み",
        reading: "うでぐみ",
        body: "crossed arms",
        category: Category::Pose,
    },
    Preset {
        label: "走り",
        reading: "はしり",
        body: "running, dynamic pose",
        category: Category::Pose,
    },
    Preset {
        label: "アニメ塗り",
        reading: "あにめぬり",
        body: "anime coloring, cel shading",
        category: Category::Style,
    },
    Preset {
        label: "水彩風",
        reading: "すいさいふう",
        body: "watercolor (medium)",
        category: Category::Style,
    },
    Preset {
        label: "シネマティック照明",
        reading: "しねまてぃっくしょうめい",
        body: "cinematic lighting, dramatic shadow",
        category: Category::Style,
    },
    Preset {
        label: "柔らかい光",
        reading: "やわらかいひかり",
        body: "soft lighting, warm atmosphere",
        category: Category::Style,
    },
    Preset {
        label: "厚塗り",
        reading: "あつぬり",
        body: "painterly, impasto, rich texture",
        category: Category::Style,
    },
];

/// Imports the built-in presets, skipping any whose folded label already exists.
///
/// # Errors
///
/// When the database fails.
pub fn seed(conn: &Connection, now: i64) -> Result<Seeded, Refused> {
    let mut added = 0;
    let mut skipped = 0;
    for preset in PRESETS {
        let given = Given {
            label: preset.label.to_owned(),
            reading: Some(preset.reading.to_owned()),
            body: preset.body.to_owned(),
            category: preset.category,
        };
        match sets::create(conn, &given, now) {
            Ok(_) => added += 1,
            Err(Refused::Conflict(_)) => skipped += 1,
            Err(error) => return Err(error),
        }
    }
    Ok(Seeded { added, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeding_presets_is_idempotent_and_skips_existing_labels() {
        let conn = crate::db::memory();
        let first = seed(&conn, 100).unwrap();
        assert_eq!(first.added, PRESETS.len());
        assert_eq!(first.skipped, 0);

        let second = seed(&conn, 200).unwrap();
        assert_eq!(second.added, 0);
        assert_eq!(second.skipped, PRESETS.len());

        let compositions = sets::list(&conn, Some(Category::Composition)).unwrap();
        assert_eq!(compositions.len(), 6);
        let poses = sets::list(&conn, Some(Category::Pose)).unwrap();
        assert_eq!(poses.len(), 6);
        let styles = sets::list(&conn, Some(Category::Style)).unwrap();
        assert_eq!(styles.len(), 5);
    }
}
