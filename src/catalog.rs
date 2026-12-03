//! The model catalogs of the desk: the one built in, and those the settings add.
use image_desk_catalog::Catalog;
use std::{
    fmt,
    path::{Path, PathBuf},
};

use crate::config;

/// The catalog built into the desk (`catalog.yaml`).
pub const BUILT_IN: &str = include_str!("../catalog.yaml");

/// Where a catalog the settings add is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Web(String),
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => write!(f, "{}", path.display()),
            Self::Web(url) => f.write_str(url),
        }
    }
}

/// Where each of the `catalogs` of the settings is read from: an http(s) address, or a file,
/// whose relative path is from `folder`, the folder of the settings file.
#[must_use]
pub fn sources(catalogs: &[String], folder: &Path) -> Vec<Source> {
    catalogs
        .iter()
        .map(|catalog| {
            if config::is_web(catalog) {
                Source::Web(catalog.clone())
            } else {
                Source::File(folder.join(catalog))
            }
        })
        .collect()
}

/// The catalog built in, followed by those of `sources` in their order.
///
/// # Errors
///
/// Tells, naming the source, which catalog could not be read, is not a catalog, or offers a
/// model or a file another one has otherwise.
pub async fn load(sources: &[Source], http: &reqwest::Client) -> Result<Catalog, String> {
    let mut catalog = image_desk_catalog::parse(BUILT_IN)
        .map_err(|error| format!("the built-in catalog: {error}"))?;
    for source in sources {
        read(source, http)
            .await
            .and_then(|text| image_desk_catalog::parse(&text))
            .and_then(|more| catalog.merge(more))
            .map_err(|error| format!("catalog {source}: {error}"))?;
    }
    Ok(catalog)
}

/// The text of the catalog at `source`.
async fn read(source: &Source, http: &reqwest::Client) -> Result<String, String> {
    match source {
        Source::File(path) => std::fs::read_to_string(path).map_err(|error| error.to_string()),
        Source::Web(url) => {
            let answer = http
                .get(url)
                .send()
                .await
                .map_err(|error| crate::whole(&error))?;
            let status = answer.status();
            if !status.is_success() {
                return Err(format!("HTTP {status}"));
            }
            answer.text().await.map_err(|error| crate::whole(&error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image_desk_catalog::Family;

    #[test]
    fn the_built_in_catalog_is_whole_and_offers_every_family() {
        let catalog = image_desk_catalog::parse(BUILT_IN).unwrap();
        for family in [
            Family::Sdxl,
            Family::Anima,
            Family::Krea2,
            Family::MossImage,
        ] {
            assert!(
                catalog.models.iter().any(|model| model.family == family),
                "no {family:?} model"
            );
        }
    }

    #[test]
    fn a_catalog_is_from_the_web_by_its_address_or_else_a_file_beside_the_settings() {
        let folder = Path::new("/etc/image-desk");
        assert_eq!(
            sources(
                &[
                    "extra.yaml".into(),
                    "more/models.yaml".into(),
                    "/srv/models.yaml".into(),
                    "https://example.com/models.yaml".into(),
                    "http://127.0.0.1:8080/models.yaml".into(),
                ],
                folder
            ),
            [
                Source::File(folder.join("extra.yaml")),
                Source::File(folder.join("more/models.yaml")),
                Source::File("/srv/models.yaml".into()),
                Source::Web("https://example.com/models.yaml".into()),
                Source::Web("http://127.0.0.1:8080/models.yaml".into()),
            ]
        );
    }

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A catalog of one made-up model, `id`.
    fn extra(id: &str) -> String {
        format!(
            "\
files:
  checkpoints/{id}.safetensors:
    url: https://example.com/{id}.safetensors
    sha256: {SUM}
    size: 100
    role: model
models:
  - id: {id}
    family: sdxl
    name: Extra
    files:
      - path: checkpoints/{id}.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
"
        )
    }

    #[tokio::test]
    async fn the_catalogs_of_the_settings_follow_the_one_built_in() {
        let dir = tempfile::tempdir().unwrap();
        for id in ["extra-one", "extra-two"] {
            std::fs::write(dir.path().join(format!("{id}.yaml")), extra(id)).unwrap();
        }
        let built_in = image_desk_catalog::parse(BUILT_IN).unwrap();
        let catalog = load(
            &sources(
                &["extra-two.yaml".into(), "extra-one.yaml".into()],
                dir.path(),
            ),
            &reqwest::Client::new(),
        )
        .await
        .unwrap();
        let ids: Vec<_> = catalog
            .models
            .iter()
            .map(|model| model.id.as_str())
            .collect();
        let mut expected: Vec<_> = built_in
            .models
            .iter()
            .map(|model| model.id.as_str())
            .collect();
        expected.extend(["extra-two", "extra-one"]);
        assert_eq!(ids, expected);
    }

    #[tokio::test]
    async fn a_catalog_that_cannot_be_read_or_used_is_told_with_its_source() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.yaml");
        std::fs::write(&broken, extra("Broken")).unwrap();
        let clash = dir.path().join("clash.yaml");
        let built_in = image_desk_catalog::parse(BUILT_IN).unwrap();
        std::fs::write(&clash, extra(&built_in.models[0].id)).unwrap();
        let missing = dir.path().join("missing.yaml");
        for (path, told) in [
            (&broken, "Broken"),
            (&clash, built_in.models[0].id.as_str()),
            (&missing, ""),
        ] {
            let error = load(&[Source::File(path.clone())], &reqwest::Client::new())
                .await
                .expect_err(&path.display().to_string());
            assert!(error.contains(&path.display().to_string()), "{error}");
            assert!(error.contains(told), "{error}");
        }
    }
}
