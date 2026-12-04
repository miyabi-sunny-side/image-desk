//! What a gacha is asked for with, and what it is drawn from: the model, the prompts and the
//! settings the catalog recommended when it was asked for, which its finished pictures are
//! drawn with as well, whatever the catalog says by then.
use image_desk_catalog::{Catalog, Family, Gacha, Settings};
use serde::{Deserialize, Serialize};

/// The largest seed: the largest whole number a page's JavaScript holds exactly.
pub const SEED_MAX: u64 = (1 << 53) - 1;
/// The most candidates one gacha draws.
pub const COUNT_MAX: u32 = 100;
/// The sides a picture may have, in pixels, and what they are a multiple of.
pub const SIDE_MIN: u32 = 256;
pub const SIDE_MAX: u32 = 2048;
pub const SIDE_STEP: u32 = 16;

/// A gacha as it is asked for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The id of a model of the catalogs.
    pub model: String,
    pub positive: String,
    #[serde(default)]
    pub negative: String,
    /// The size of the pictures: what the catalog recommends for the model when not told.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// How many candidates to draw, each of its own seed.
    pub count: u32,
    /// The seed of the first candidate; the others follow it one by one. Chosen by the desk
    /// when not told.
    #[serde(default)]
    pub seed: Option<u64>,
}

/// What the pictures of a gacha and the finished pictures of its candidates are drawn from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Recipe {
    pub model: String,
    pub family: Family,
    /// The prompts as they were written.
    pub positive: String,
    pub negative: String,
    /// The prompts as the family of the model was sent them.
    pub sent: Prompts,
    pub settings: Settings,
    pub gacha: Gacha,
}

/// A positive and a negative prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prompts {
    pub positive: String,
    pub negative: String,
}

/// The recipe of the gacha `asked` and the seeds of its candidates, by `catalog`; `random`
/// chooses the first seed when it is not told, and `render` writes a prompt as a family of
/// models is sent it.
///
/// # Errors
///
/// Tells what of `asked` cannot be drawn, or why a prompt could not be written.
pub fn gacha(
    catalog: &Catalog,
    asked: Asked,
    random: u64,
    render: &dyn Fn(&str, Family) -> Result<String, String>,
) -> Result<(Recipe, Vec<u64>), String> {
    let model = catalog
        .model(&asked.model)
        .ok_or_else(|| format!("model: there is no model `{}` in the catalogs", asked.model))?;
    if asked.positive.trim().is_empty() {
        return Err("positive: the prompt is empty".into());
    }
    if !(1..=COUNT_MAX).contains(&asked.count) {
        return Err(format!(
            "count: {} is not from 1 to {COUNT_MAX}",
            asked.count
        ));
    }
    let side = |name: &str, side: u32| {
        if (SIDE_MIN..=SIDE_MAX).contains(&side) && side.is_multiple_of(SIDE_STEP) {
            Ok(side)
        } else {
            Err(format!(
                "{name}: {side} is not a multiple of {SIDE_STEP} from {SIDE_MIN} to {SIDE_MAX}"
            ))
        }
    };
    let recommended = &model.recommended;
    let settings = Settings {
        width: side("width", asked.width.unwrap_or(recommended.width))?,
        height: side("height", asked.height.unwrap_or(recommended.height))?,
        ..recommended.clone()
    };
    // the last seed is the first and the others that follow it
    let others = u64::from(asked.count - 1);
    let first = match asked.seed {
        Some(seed) if seed <= SEED_MAX - others => seed,
        Some(seed) => {
            return Err(format!(
                "seed: {seed} and the {others} that follow it are not all at most {SEED_MAX}"
            ));
        }
        None => random % (SEED_MAX - others + 1),
    };
    let sent = Prompts {
        positive: render(&asked.positive, model.family)?,
        negative: render(&asked.negative, model.family)?,
    };
    if sent.positive.trim().is_empty() {
        return Err("positive: the prompt holds no item".into());
    }
    let recipe = Recipe {
        model: model.id.clone(),
        family: model.family,
        positive: asked.positive,
        negative: asked.negative,
        sent,
        settings,
        gacha: model.gacha,
    };
    Ok((recipe, (first..=first + others).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn catalog() -> Catalog {
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/one.safetensors: {{url: https://example.com/one, sha256: {SUM}, size: 1, role: model}}
  text_encoders/te.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
models:
  - id: one
    family: anima
    name: One
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1344, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.4}}
"
        ))
        .unwrap()
    }

    /// Writes a prompt as it is.
    fn plain() -> impl Fn(&str, Family) -> Result<String, String> {
        |text, _| Ok(text.to_owned())
    }

    fn asked() -> Asked {
        Asked {
            model: "one".into(),
            positive: "a lighthouse on a cliff".into(),
            negative: String::new(),
            width: None,
            height: None,
            count: 3,
            seed: Some(1000),
        }
    }

    #[test]
    fn a_gacha_takes_the_settings_the_catalog_recommends_for_its_model_now() {
        let (recipe, _) = gacha(&catalog(), asked(), 0, &plain()).unwrap();
        assert_eq!(
            recipe,
            Recipe {
                model: "one".into(),
                family: Family::Anima,
                positive: "a lighthouse on a cliff".into(),
                negative: String::new(),
                sent: Prompts {
                    positive: "a lighthouse on a cliff".into(),
                    negative: String::new(),
                },
                settings: Settings {
                    width: 1024,
                    height: 1344,
                    steps: 10,
                    cfg: 1.0,
                    sampler: "euler".into(),
                    scheduler: "simple".into(),
                },
                gacha: Gacha { cut: 0.4 },
            }
        );
    }

    #[test]
    fn the_prompts_are_kept_as_written_and_as_the_family_of_the_model_is_sent_them() {
        let render =
            |text: &str, family: Family| Ok(format!("{family:?}: {}", text.to_uppercase()));
        let asked = Asked {
            negative: "blurry".into(),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), asked, 0, &render).unwrap();
        assert_eq!(recipe.positive, "a lighthouse on a cliff");
        assert_eq!(
            recipe.sent,
            Prompts {
                positive: "Anima: A LIGHTHOUSE ON A CLIFF".into(),
                negative: "Anima: BLURRY".into(),
            }
        );
        let separators = Asked {
            positive: " , \n ,".into(),
            ..self::asked()
        };
        let render = |text: &str, _: Family| Ok(text.replace([',', '\n'], "").trim().to_owned());
        let error = gacha(&catalog(), separators, 0, &render).unwrap_err();
        assert!(
            error.contains("positive"),
            "nothing is left to send: {error}"
        );
        let refuse = |_: &str, _: Family| Err("the dictionary failed".to_owned());
        assert_eq!(
            gacha(&catalog(), self::asked(), 0, &refuse).unwrap_err(),
            "the dictionary failed"
        );
    }

    #[test]
    fn the_size_asked_for_takes_the_place_of_the_one_recommended() {
        let asked = Asked {
            width: Some(832),
            height: Some(1216),
            negative: "blurry".into(),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), asked, 0, &plain()).unwrap();
        assert_eq!((recipe.settings.width, recipe.settings.height), (832, 1216));
        assert_eq!(recipe.negative, "blurry");
    }

    #[test]
    fn the_candidates_have_the_seeds_that_follow_the_one_asked_for() {
        let (_, seeds) = gacha(&catalog(), asked(), 0, &plain()).unwrap();
        assert_eq!(seeds, [1000, 1001, 1002]);
        let last = Asked {
            seed: Some(SEED_MAX - 2),
            ..asked()
        };
        let (_, seeds) = gacha(&catalog(), last, 0, &plain()).unwrap();
        assert_eq!(seeds, [SEED_MAX - 2, SEED_MAX - 1, SEED_MAX]);
    }

    #[test]
    fn without_a_seed_the_desk_chooses_one_whose_followers_all_fit() {
        let unseeded = || Asked {
            seed: None,
            count: 25,
            ..asked()
        };
        let (_, seeds) = gacha(&catalog(), unseeded(), 12_345, &plain()).unwrap();
        assert_eq!(seeds.len(), 25);
        assert!(
            seeds.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{seeds:?}"
        );
        let (_, other) = gacha(&catalog(), unseeded(), 67_890, &plain()).unwrap();
        assert_ne!(seeds[0], other[0], "another choice, another seed");
        for random in [0, u64::MAX, SEED_MAX, SEED_MAX - 24, SEED_MAX + 1] {
            let (_, seeds) = gacha(&catalog(), unseeded(), random, &plain()).unwrap();
            assert!(seeds[24] <= SEED_MAX, "{random}: {seeds:?}");
        }
    }

    #[test]
    fn what_cannot_be_drawn_is_refused_by_name() {
        for (asked, named) in [
            (
                Asked {
                    model: "two".into(),
                    ..asked()
                },
                "two",
            ),
            (
                Asked {
                    positive: " \n".into(),
                    ..asked()
                },
                "prompt",
            ),
            (
                Asked {
                    count: 0,
                    ..asked()
                },
                "count",
            ),
            (
                Asked {
                    count: COUNT_MAX + 1,
                    ..asked()
                },
                "count",
            ),
            (
                Asked {
                    width: Some(1000),
                    ..asked()
                },
                "width",
            ),
            (
                Asked {
                    height: Some(SIDE_MIN - SIDE_STEP),
                    ..asked()
                },
                "height",
            ),
            (
                Asked {
                    width: Some(SIDE_MAX + SIDE_STEP),
                    ..asked()
                },
                "width",
            ),
            (
                Asked {
                    seed: Some(SEED_MAX - 1),
                    ..asked()
                },
                "seed",
            ),
        ] {
            let error =
                gacha(&catalog(), asked.clone(), 0, &plain()).expect_err(&format!("{asked:?}"));
            assert!(error.contains(named), "{asked:?}: {error}");
        }
        // the sides at the ends of what is allowed
        let edges = Asked {
            width: Some(SIDE_MIN),
            height: Some(SIDE_MAX),
            count: COUNT_MAX,
            ..asked()
        };
        assert!(gacha(&catalog(), edges, 0, &plain()).is_ok());
    }
}
