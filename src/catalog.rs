//! The model catalogs of the desk, read from the files and addresses the settings name.
use image_desk_catalog::Catalog;
use std::path::Path;

pub use image_desk_catalog::Source;

/// Where each of the `catalogs` of the settings is read from: an http(s) address, or a file,
/// whose relative path is from `folder`, the folder of the settings file.
#[must_use]
pub fn sources(catalogs: &[String], folder: &Path) -> Vec<Source> {
    catalogs
        .iter()
        .map(|catalog| Source::of(catalog, folder))
        .collect()
}

/// The catalogs of `sources`, merged in their order. Returns an empty catalog when `sources` is
/// empty.
///
/// # Errors
///
/// Tells, naming the source, which catalog could not be read, is not a catalog, or offers a
/// model or a file another one has otherwise.
pub async fn load(sources: &[Source], http: &reqwest::Client) -> Result<Catalog, String> {
    let mut catalog = Catalog::default();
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
            image_desk_catalog::web_checked(url)?;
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
    async fn without_sources_the_catalog_is_empty() {
        let catalog = load(&[], &reqwest::Client::new()).await.unwrap();
        assert!(catalog.models.is_empty());
        assert!(catalog.tools.is_empty());
        assert!(catalog.files.is_empty());
    }

    #[tokio::test]
    async fn the_catalogs_of_the_settings_are_loaded_in_order() {
        let dir = tempfile::tempdir().unwrap();
        for id in ["extra-one", "extra-two"] {
            std::fs::write(dir.path().join(format!("{id}.yaml")), extra(id)).unwrap();
        }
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
        assert_eq!(ids, ["extra-two", "extra-one"]);
    }

    #[tokio::test]
    async fn a_catalog_that_cannot_be_read_or_used_is_told_with_its_source() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.yaml");
        std::fs::write(&first, extra("same-id")).unwrap();
        let broken = dir.path().join("broken.yaml");
        std::fs::write(&broken, extra("Broken")).unwrap();
        let clash = dir.path().join("clash.yaml");
        std::fs::write(&clash, extra("same-id")).unwrap();
        let missing = dir.path().join("missing.yaml");
        for (list, path, told) in [
            (vec![Source::File(broken.clone())], &broken, "Broken"),
            (
                vec![Source::File(first.clone()), Source::File(clash.clone())],
                &clash,
                "same-id",
            ),
            (vec![Source::File(missing.clone())], &missing, ""),
        ] {
            let error = load(&list, &reqwest::Client::new())
                .await
                .expect_err(&path.display().to_string());
            assert!(error.contains(&path.display().to_string()), "{error}");
            assert!(error.contains(told), "{error}");
        }
        // over http from another machine, it is not asked for at all
        let web = Source::Web("http://192.0.2.1:9/models.yaml".to_owned());
        let error = load(&[web], &reqwest::Client::new()).await.unwrap_err();
        assert!(
            error.contains("192.0.2.1") && error.contains("https"),
            "{error}"
        );
    }
}
