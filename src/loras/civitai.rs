//! What the desk reads of Civitai (and of Civitai.red, which answers the same API): where a LoRA
//! is asked for from, its family by the base model its publisher names, the version of a
//! model and its file, its preview, and the name a prompt writes it by. Nothing here goes on
//! the network.
use image_desk_catalog::Family;
use serde::{Deserialize, Serialize};

use super::store::State;

/// Where Civitai answers when a model is asked for by its number alone.
pub const CIVITAI: &str = "https://civitai.com";

/// The level of an image of Civitai that is for all ages: the lowest.
pub const ALL_AGES: u32 = 1;

/// Where the desk asks Civitai: the origins of its sites (`https://civitai.com`), and of the
/// hosts of its images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sites {
    sites: Vec<String>,
    images: Vec<String>,
}

impl Sites {
    /// Civitai and Civitai.red, and the host of their images, over https.
    #[must_use]
    pub fn civitai() -> Self {
        Self {
            sites: vec![CIVITAI.to_owned(), "https://civitai.red".to_owned()],
            images: vec!["https://image.civitai.com".to_owned()],
        }
    }

    /// These, and the origin `more` for all, which stands in for Civitai in the tests.
    #[must_use]
    pub fn and(mut self, more: &str) -> Self {
        let more = more.trim().trim_end_matches('/').to_lowercase();
        self.sites.push(more.clone());
        self.images.push(more);
        self
    }

    /// The site of Civitai `url` is at (its origin), if it is at one.
    #[must_use]
    pub fn site(&self, url: &str) -> Option<String> {
        origin(url).filter(|origin| self.sites.contains(origin))
    }

    /// Resolves a search `site` parameter (e.g. `"civitai.com"`, `"civitai.red"`, or an allowed
    /// full origin) into an allowed origin. Defaults to [`CIVITAI`] when omitted or empty.
    ///
    /// # Errors
    ///
    /// When `site` is not an allowed Civitai origin.
    pub fn search_origin(&self, site: Option<&str>) -> Result<String, String> {
        let raw = site.unwrap_or("civitai.com").trim();
        let candidate = if raw.is_empty() {
            CIVITAI.to_owned()
        } else if raw.contains("://") {
            raw.to_owned()
        } else {
            format!("https://{raw}")
        };
        self.site(&candidate).ok_or_else(|| {
            format!("site: {raw:?} is not an allowed Civitai site (civitai.com or civitai.red)")
        })
    }

    /// Whether `url` is of an image of Civitai.
    #[must_use]
    pub fn image(&self, url: &str) -> bool {
        origin(url).is_some_and(|origin| self.images.contains(&origin))
    }

    /// The sites of this build: those of Civitai, and in a build for tests (with debug
    /// assertions) the origin [`STAND_IN`] gives, where the tests stand in for Civitai.
    #[must_use]
    pub fn here() -> Self {
        #[cfg(debug_assertions)]
        if let Ok(more) = std::env::var(STAND_IN) {
            return Self::civitai().and(&more);
        }
        Self::civitai()
    }
}

/// The origin of `url` (`https://civitai.com`, the port only when one is written), in lower
/// case; none for an address with userinfo, or of no web.
fn origin(raw: &str) -> Option<String> {
    let authority = raw
        .split_once("://")?
        .1
        .split(['/', '\\', '?', '#'])
        .next()
        .unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let host = url.host_str()?.to_lowercase();
    Some(match url.port() {
        Some(port) => format!("{}://{host}:{port}", url.scheme()),
        None => format!("{}://{host}", url.scheme()),
    })
}

/// The most bytes of the file of a LoRA: none of them is near.
pub const MOST_FILE: u64 = 4 << 30;

/// The variable of the environment that names where the tests stand in for Civitai, which only a
/// build for tests reads.
pub const STAND_IN: &str = "IMAGE_DESK_CIVITAI_STAND_IN";

/// A LoRA as it is asked for: the site that publishes it, its model, and its version when one
/// is named (the latest otherwise).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// The scheme and host the API is asked at (`https://civitai.com`).
    pub site: String,
    pub model: Option<u64>,
    pub version: Option<u64>,
}

/// What `source` asks for: the number of a model, `model@version`, or the address of a model
/// (`/models/<id>`, with `?modelVersionId=<id>`) or of the download of a version
/// (`/api/download/models/<id>`). `version` names the version when the source does not.
///
/// # Errors
///
/// Tells what of `source` names no model.
pub fn asked(source: &str, version: Option<u64>, sites: &Sites) -> Result<Asked, String> {
    let source = source.trim();
    let number = |text: &str| text.parse::<u64>().ok().filter(|number| *number > 0);
    let refused = || format!("source: {source:?} names no model of Civitai");
    let mut found = if let Some(model) = number(source) {
        Asked {
            site: CIVITAI.to_owned(),
            model: Some(model),
            version: None,
        }
    } else if let Some((model, version)) = source.split_once('@') {
        Asked {
            site: CIVITAI.to_owned(),
            model: Some(number(model).ok_or_else(refused)?),
            version: Some(number(version).ok_or_else(refused)?),
        }
    } else {
        let url = reqwest::Url::parse(source).map_err(|_| refused())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(refused());
        }
        let site = sites.site(source).ok_or_else(|| {
            format!(
                "source: {source:?} is no address of Civitai (https://civitai.com or \
                 https://civitai.red)"
            )
        })?;
        let parts: Vec<&str> = url
            .path_segments()
            .map(Iterator::collect)
            .unwrap_or_default();
        let named = url
            .query_pairs()
            .find(|(key, _)| key == "modelVersionId")
            .and_then(|(_, value)| number(&value));
        match parts.as_slice() {
            ["models", model, ..] => Asked {
                site,
                model: Some(number(model).ok_or_else(refused)?),
                version: named,
            },
            ["api", "download", "models", version, ..] => Asked {
                site,
                model: None,
                version: Some(number(version).ok_or_else(refused)?),
            },
            _ => return Err(refused()),
        }
    };
    if version.is_some() {
        found.version = version;
    }
    Ok(found)
}

/// The family of models a LoRA made for `base_model` is drawn with, if the desk knows it.
#[must_use]
pub fn family_of(base_model: &str) -> Option<Family> {
    // the names Civitai gives the base models (`baseModel` of a version); Pony V7 is no SDXL
    match base_model {
        "SDXL 1.0" | "SDXL 0.9" | "SDXL Turbo" | "SDXL Lightning" | "SDXL Hyper"
        | "SDXL Distilled" | "Pony" | "Illustrious" | "NoobAI" => Some(Family::Sdxl),
        "Anima" => Some(Family::Anima),
        "Krea 2" => Some(Family::Krea2),
        "MOSS Image" => Some(Family::MossImage),
        _ => None,
    }
}

/// An image of a version, by its address and the level Civitai gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Image {
    pub url: String,
    pub level: u32,
}

/// The file of a version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub name: String,
    pub url: String,
    /// In lowercase hexadecimal.
    pub sha256: String,
    pub size: u64,
}

/// A version of a LoRA, as Civitai tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub model: u64,
    pub id: u64,
    /// The name of the model, and of the version.
    pub title: String,
    pub name: String,
    pub base_model: String,
    pub trained_words: Vec<String>,
    pub file: Download,
    pub images: Vec<Image>,
}

/// Deserializes a value, treating JSON `null` as `T::default()`.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

/// Selects and validates the installable SafeTensors file of a version.
fn installable_file(files: &[ToldFile], sites: &Sites) -> Result<Download, String> {
    let safetensors = |file: &&ToldFile| {
        file.kind.as_deref() == Some("Model")
            && file.metadata.format.as_deref() == Some("SafeTensor")
    };
    let file = files
        .iter()
        .filter(safetensors)
        .find(|file| file.primary)
        .or_else(|| files.iter().find(safetensors))
        .ok_or("the version has no SafeTensors file")?;
    let sha256 = file
        .hashes
        .get("SHA256")
        .and_then(serde_json::Value::as_str)
        .map(str::to_lowercase)
        .filter(|sum| sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("its file has no SHA-256 to check it by")?;
    let url = file
        .download_url
        .as_deref()
        .filter(|url| sites.site(url).is_some())
        .ok_or("its file is not at Civitai")?;
    let size_kb = file
        .size_kb
        .filter(|kb| kb.is_finite() && *kb >= 0.0)
        .ok_or("its file has no size")?;
    // Civitai tells the size in KiB, of whole bytes
    let size: u64 = format!("{:.0}", size_kb * 1024.0)
        .parse()
        .map_err(|_| "its file has no size".to_owned())?;
    if size > MOST_FILE {
        return Err(format!(
            "its file is {size} bytes, and a LoRA is {} GiB at most",
            MOST_FILE >> 30
        ));
    }
    Ok(Download {
        name: file.name.clone().unwrap_or_default(),
        url: url.to_owned(),
        sha256,
        size,
    })
}

/// Cleans trained words by trimming whitespace and dropping empty or null entries.
fn parse_trained_words(words: Vec<Option<String>>) -> Vec<String> {
    words
        .into_iter()
        .flatten()
        .map(|word| word.trim().to_owned())
        .filter(|word| !word.is_empty())
        .collect()
}

/// Filters Civitai images to allowed image hosts with a known maturity level.
fn parse_images(images: Vec<ToldImage>, sites: &Sites) -> Vec<Image> {
    images
        .into_iter()
        .filter_map(|image| {
            let url = image.url?;
            let level = image.level?;
            sites.image(&url).then_some(Image { url, level })
        })
        .collect()
}

/// The version `text` (the answer of `/api/v1/model-versions/<id>`) tells of.
///
/// # Errors
///
/// When it is no version, not of a LoRA, or has no SafeTensors file with its SHA-256.
pub fn version(text: &str, sites: &Sites) -> Result<Version, String> {
    let told: Told = serde_json::from_str(text)
        .map_err(|error| format!("the version is not of the form Civitai answers: {error}"))?;
    lora(&told.model.kind)?;
    let file = installable_file(&told.files, sites)?;
    Ok(Version {
        model: told.model_id,
        id: told.id,
        title: told.model.name,
        name: told.name,
        base_model: told.base_model,
        trained_words: parse_trained_words(told.trained_words),
        file,
        images: parse_images(told.images, sites),
    })
}

/// Whether a model of `kind` is loaded as a LoRA: LyCORIS and DoRA are.
fn lora(kind: &str) -> Result<(), String> {
    if matches!(kind, "LORA" | "LoCon" | "DoRA") {
        Ok(())
    } else {
        Err(format!("the model is a {kind}, not a LoRA"))
    }
}

/// A version as Civitai answers it, as far as the desk reads it.
#[derive(Deserialize)]
struct Told {
    id: u64,
    #[serde(rename = "modelId")]
    model_id: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    name: String,
    #[serde(rename = "baseModel", default, deserialize_with = "null_as_default")]
    base_model: String,
    #[serde(rename = "trainedWords", default, deserialize_with = "null_as_default")]
    trained_words: Vec<Option<String>>,
    model: ToldModel,
    #[serde(default, deserialize_with = "null_as_default")]
    files: Vec<ToldFile>,
    #[serde(default, deserialize_with = "null_as_default")]
    images: Vec<ToldImage>,
}

#[derive(Deserialize)]
struct ToldModel {
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct ToldFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(rename = "sizeKB", default)]
    size_kb: Option<f64>,
    #[serde(default, deserialize_with = "null_as_default")]
    primary: bool,
    #[serde(default, deserialize_with = "null_as_default")]
    metadata: ToldFormat,
    #[serde(default, deserialize_with = "null_as_default")]
    hashes: std::collections::HashMap<String, serde_json::Value>,
    #[serde(rename = "downloadUrl", default)]
    download_url: Option<String>,
}

#[derive(Deserialize, Default)]
struct ToldFormat {
    #[serde(default)]
    format: Option<String>,
}

#[derive(Deserialize)]
struct ToldImage {
    #[serde(default)]
    url: Option<String>,
    #[serde(rename = "nsfwLevel", default)]
    level: Option<u32>,
}

/// The latest version of the model `text` (the answer of `/api/v1/models/<id>`) tells of.
///
/// # Errors
///
/// When it is no model, not a LoRA, or has no version.
pub fn latest(text: &str) -> Result<u64, String> {
    #[derive(Deserialize)]
    struct Model {
        #[serde(rename = "type")]
        kind: String,
        #[serde(rename = "modelVersions")]
        versions: Vec<Id>,
    }
    #[derive(Deserialize)]
    struct Id {
        id: u64,
    }
    let model: Model = serde_json::from_str(text)
        .map_err(|error| format!("the model is not of the form Civitai answers: {error}"))?;
    lora(&model.kind)?;
    model
        .versions
        .first()
        .map(|version| version.id)
        .ok_or_else(|| "the model has no version".to_owned())
}

/// A version of a LoRA returned by Civitai model search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchVersion {
    pub version_id: u64,
    pub name: String,
    pub base_model: String,
    pub family: Option<Family>,
    pub trained_words: Vec<String>,
    pub size: u64,
    pub preview: Option<String>,
    pub installed_state: Option<State>,
}

/// A LoRA model returned by Civitai model search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchModel {
    pub model_id: u64,
    pub site: String,
    pub name: String,
    pub creator: String,
    pub downloads: u64,
    pub versions: Vec<SearchVersion>,
}

/// A parsed page of Civitai model search results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    pub items: Vec<SearchModel>,
    pub next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct ToldSearch {
    #[serde(default, deserialize_with = "null_as_default")]
    items: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "null_as_default")]
    metadata: ToldMetadata,
}

#[derive(Deserialize, Default)]
struct ToldMetadata {
    #[serde(rename = "nextCursor", default)]
    next_cursor: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct ToldSearchModel {
    id: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    name: String,
    #[serde(rename = "type", default, deserialize_with = "null_as_default")]
    kind: String,
    #[serde(default)]
    creator: Option<ToldCreator>,
    #[serde(default)]
    stats: Option<ToldStats>,
    #[serde(
        rename = "modelVersions",
        default,
        deserialize_with = "null_as_default"
    )]
    versions: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct ToldCreator {
    #[serde(default)]
    username: Option<String>,
}

#[derive(Deserialize, Default)]
struct ToldStats {
    #[serde(
        rename = "downloadCount",
        default,
        deserialize_with = "null_as_default"
    )]
    download_count: u64,
}

#[derive(Deserialize)]
struct ToldSearchVersion {
    id: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    name: String,
    #[serde(rename = "baseModel", default)]
    base_model: Option<String>,
    #[serde(rename = "trainedWords", default, deserialize_with = "null_as_default")]
    trained_words: Vec<Option<String>>,
    #[serde(default, deserialize_with = "null_as_default")]
    files: Vec<serde_json::Value>,
    #[serde(default, deserialize_with = "null_as_default")]
    images: Vec<serde_json::Value>,
}

fn parse_search_version(
    ver: ToldSearchVersion,
    sites: &Sites,
    restricted_on: bool,
) -> Option<SearchVersion> {
    let files: Vec<ToldFile> = ver
        .files
        .into_iter()
        .filter_map(|raw| serde_json::from_value::<ToldFile>(raw).ok())
        .collect();
    let file = installable_file(&files, sites).ok()?;
    let raw_images: Vec<ToldImage> = ver
        .images
        .into_iter()
        .filter_map(|raw| serde_json::from_value::<ToldImage>(raw).ok())
        .collect();
    let images = parse_images(raw_images, sites);
    let base_model = ver.base_model.unwrap_or_default();
    Some(SearchVersion {
        version_id: ver.id,
        name: ver.name,
        family: family_of(&base_model),
        base_model,
        trained_words: parse_trained_words(ver.trained_words),
        size: file.size,
        preview: preview(&images, restricted_on).map(|image| image.url.clone()),
        installed_state: None,
    })
}

/// Parses a `/api/v1/models` search response from Civitai.
///
/// Excludes non-LoRA models, versions without an installable `SafeTensor` file (with a 64-hex
/// SHA-256 on an allowed Civitai site and <= 4 GiB), and models left with no installable
/// versions. Malformed individual items, versions, files, or images are skipped so one bad
/// record does not fail the entire page. Preview images are filtered by `sites.image` and
/// age restriction (`restricted_on`).
///
/// # Errors
///
/// When `text` is not valid JSON matching Civitai's search response shape.
pub fn parse_search(
    text: &str,
    site: &str,
    sites: &Sites,
    restricted_on: bool,
) -> Result<SearchPage, String> {
    let told: ToldSearch = serde_json::from_str(text).map_err(|error| {
        format!("the search answer is not of the form Civitai answers: {error}")
    })?;
    let next_cursor = match told.metadata.next_cursor {
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };
    let mut items = Vec::new();
    for raw_model in told.items {
        let Ok(model) = serde_json::from_value::<ToldSearchModel>(raw_model) else {
            continue;
        };
        if lora(&model.kind).is_err() {
            continue;
        }
        let versions: Vec<SearchVersion> = model
            .versions
            .into_iter()
            .filter_map(|raw_ver| serde_json::from_value::<ToldSearchVersion>(raw_ver).ok())
            .filter_map(|ver| parse_search_version(ver, sites, restricted_on))
            .collect();
        if versions.is_empty() {
            continue;
        }
        items.push(SearchModel {
            model_id: model.id,
            site: site.to_owned(),
            name: model.name,
            creator: model
                .creator
                .and_then(|creator| creator.username)
                .unwrap_or_default(),
            downloads: model.stats.map_or(0, |stats| stats.download_count),
            versions,
        });
    }
    Ok(SearchPage { items, next_cursor })
}

/// The image of `images` shown for a LoRA: the first for all ages while the restricted
/// categories are off, the first of all while they are on.
#[must_use]
pub fn preview(images: &[Image], on: bool) -> Option<&Image> {
    images.iter().find(|image| on || image.level == ALL_AGES)
}

/// `name` as a prompt writes a LoRA by (`<lora:name>`): lowercase letters, digits, `_`, `-` and
/// `.`, from a letter or a digit, at most 64 characters.
///
/// # Errors
///
/// Tells what of `name` cannot be written so.
pub fn checked_name(name: &str) -> Result<String, String> {
    let name = name.trim().to_lowercase();
    let allowed =
        |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-' | '.');
    let begins = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    if begins && name.len() <= NAME_MOST && name.chars().all(allowed) {
        Ok(name)
    } else {
        Err(format!(
            "name: {name:?} is not of lowercase letters, digits, `_`, `-` and `.`, from a letter \
             or a digit, at most {NAME_MOST} characters"
        ))
    }
}

/// The longest name of a LoRA.
const NAME_MOST: usize = 64;

/// A name for a LoRA of `title`, which `taken` says is not taken: the title in lowercase with
/// its other characters as `_`, or `lora` when nothing is left, and a number after it when it
/// is taken.
#[must_use]
pub fn name_for(title: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            base.push(c);
        } else if !base.is_empty() && !base.ends_with('_') {
            base.push('_');
        }
    }
    let base = match base.trim_end_matches('_') {
        "" => "lora",
        trimmed => trimmed,
    };
    let cut = |base: &str, room: usize| {
        let mut cut = base[..base.len().min(room)].to_owned();
        while cut.ends_with('_') {
            cut.pop();
        }
        cut
    };
    let name = cut(base, NAME_MOST);
    if !taken(&name) {
        return name;
    }
    let mut number = 2;
    loop {
        let after = format!("_{number}");
        let name = format!("{}{after}", cut(base, NAME_MOST - after.len()));
        if !taken(&name) {
            return name;
        }
        number += 1;
    }
}

/// Whether the key of Civitai goes with a request to `url`: only to Civitai's own sites.
#[must_use]
pub fn takes_key(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let ours = |host: &str, site: &str| {
        host == site
            || host
                .strip_suffix(site)
                .is_some_and(|before| before.ends_with('.'))
    };
    url.host_str()
        .is_some_and(|host| ours(host, "civitai.com") || ours(host, "civitai.red"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `source` asks for at the sites of Civitai.
    fn asked_at(source: &str, version: Option<u64>) -> Result<Asked, String> {
        asked(source, version, &Sites::civitai())
    }

    /// The version `text` tells of, of the sites of Civitai.
    fn version_at(text: &str) -> Result<Version, String> {
        version(text, &Sites::civitai())
    }

    fn civitai(model: Option<u64>, version: Option<u64>) -> Asked {
        Asked {
            site: CIVITAI.into(),
            model,
            version,
        }
    }

    #[test]
    fn a_model_is_asked_for_by_its_number_or_its_address() {
        assert_eq!(asked_at("12345", None), Ok(civitai(Some(12345), None)));
        assert_eq!(
            asked_at(" 12345@678 ", None),
            Ok(civitai(Some(12345), Some(678)))
        );
        assert_eq!(
            asked_at("12345", Some(9)),
            Ok(civitai(Some(12345), Some(9)))
        );
        for address in [
            "https://civitai.com/models/12345",
            "https://civitai.com/models/12345/some-title",
            "https://civitai.com/models/12345?modelVersionId=678",
            "https://civitai.com/models/12345/some-title?modelVersionId=678&x=1",
        ] {
            let found = asked_at(address, None).unwrap();
            assert_eq!(
                (found.site.as_str(), found.model),
                (CIVITAI, Some(12345)),
                "{address}"
            );
        }
        assert_eq!(
            asked_at(
                "https://civitai.com/models/12345/x?modelVersionId=678",
                None
            ),
            Ok(civitai(Some(12345), Some(678)))
        );
        assert_eq!(
            asked_at("https://civitai.com/api/download/models/678", None),
            Ok(civitai(None, Some(678)))
        );
    }

    #[test]
    fn civitai_red_is_asked_at_itself_and_no_other_site_is_asked() {
        let red = asked_at("https://civitai.red/models/12345", None).unwrap();
        assert_eq!(
            (red.site.as_str(), red.model),
            ("https://civitai.red", Some(12345))
        );
        for elsewhere in [
            "http://127.0.0.1:8080/models/5",
            "http://civitai.com/models/5",
            "https://civitai.com:8443/models/5",
            "https://civitai.com.evil.example/models/5",
            "https://evil.example/models/5",
            "https://192.168.1.10/models/5",
            "https://user@civitai.com.evil.example/models/5",
            "https://:secret@civitai.com/models/5",
            "https://:@civitai.com/models/5",
        ] {
            let told = asked_at(elsewhere, None).unwrap_err();
            assert!(told.contains("civitai.com"), "{elsewhere}: {told}");
        }
        // a site the tests stand in with, which a build for tests alone takes
        let sites = Sites::civitai().and("http://127.0.0.1:8080");
        let local = asked(
            "http://127.0.0.1:8080/models/5?modelVersionId=6",
            None,
            &sites,
        )
        .unwrap();
        assert_eq!(
            local,
            Asked {
                site: "http://127.0.0.1:8080".into(),
                model: Some(5),
                version: Some(6)
            }
        );
    }

    #[test]
    fn what_names_no_model_is_refused() {
        for source in [
            "",
            "abc",
            "12a",
            "https://civitai.com/images/5",
            "https://civitai.com/models/x",
            "ftp://civitai.com/models/5",
            "0",
        ] {
            assert!(asked_at(source, None).is_err(), "{source:?}");
        }
    }

    #[test]
    fn the_base_models_of_sdxl_anima_krea2_and_moss_image_are_known() {
        for base in [
            "SDXL 1.0",
            "SDXL 0.9",
            "SDXL Turbo",
            "SDXL Lightning",
            "SDXL Hyper",
            "SDXL Distilled",
            "Pony",
            "Illustrious",
            "NoobAI",
        ] {
            assert_eq!(family_of(base), Some(Family::Sdxl), "{base}");
        }
        assert_eq!(family_of("Anima"), Some(Family::Anima));
        assert_eq!(family_of("Krea 2"), Some(Family::Krea2));
        assert_eq!(family_of("MOSS Image"), Some(Family::MossImage));
        for base in ["SD 1.5", "Pony V7", "Flux.1 D", "Qwen", "", "Other"] {
            assert_eq!(family_of(base), None, "{base}");
        }
    }

    /// A version of a made-up LoRA, its file and three images.
    fn sample() -> serde_json::Value {
        serde_json::json!({
            "id": 678, "modelId": 12345, "name": "v2", "baseModel": "Illustrious",
            "trainedWords": ["sample style", " "], "description": "<p>ignored</p>",
            "model": {"name": "Sample Lighthouse Style", "type": "LORA", "nsfw": false},
            "files": [
                {"name": "sample.pt", "type": "Model", "sizeKB": 1.0, "primary": false,
                 "metadata": {"format": "PickleTensor"}, "hashes": {"SHA256": "AA"},
                 "downloadUrl": "https://civitai.com/api/download/models/678?type=pt"},
                {"name": "sample.safetensors", "type": "Model", "sizeKB": 2.5, "primary": true,
                 "metadata": {"format": "SafeTensor"},
                 "hashes": {"SHA256": "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF"},
                 "downloadUrl": "https://civitai.com/api/download/models/678"}
            ],
            "images": [
                {"url": "https://image.civitai.com/x/a.jpeg", "nsfwLevel": 4},
                {"url": "https://image.civitai.com/x/b.jpeg", "nsfwLevel": 1},
                {"url": "https://image.civitai.com/x/c.jpeg"},
                {"url": "http://127.0.0.1:8080/d.jpeg", "nsfwLevel": 1},
                {"url": "https://image.example/e.jpeg", "nsfwLevel": 1}
            ]
        })
    }

    #[test]
    fn a_version_tells_its_model_names_words_file_and_images() {
        let found = version_at(&sample().to_string()).unwrap();
        assert_eq!(
            found,
            Version {
                model: 12345,
                id: 678,
                title: "Sample Lighthouse Style".into(),
                name: "v2".into(),
                base_model: "Illustrious".into(),
                trained_words: vec!["sample style".into()],
                file: Download {
                    name: "sample.safetensors".into(),
                    url: "https://civitai.com/api/download/models/678".into(),
                    sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
                        .into(),
                    size: 2560,
                },
                images: vec![
                    Image {
                        url: "https://image.civitai.com/x/a.jpeg".into(),
                        level: 4
                    },
                    Image {
                        url: "https://image.civitai.com/x/b.jpeg".into(),
                        level: 1
                    },
                ],
            },
            "an image without a level, or of another host, is left out"
        );
    }

    #[test]
    fn a_version_whose_file_is_elsewhere_or_too_large_is_refused() {
        let mut elsewhere = sample();
        elsewhere["files"][1]["downloadUrl"] = "http://127.0.0.1:8080/files/1".into();
        assert!(
            version_at(&elsewhere.to_string())
                .unwrap_err()
                .contains("Civitai")
        );
        let mut large = sample();
        large["files"][1]["sizeKB"] = serde_json::json!(5.0 * 1024.0 * 1024.0);
        assert!(version_at(&large.to_string()).unwrap_err().contains("GiB"));
    }

    #[test]
    fn a_version_of_no_lora_or_without_a_safetensors_file_is_refused() {
        let mut checkpoint = sample();
        checkpoint["model"]["type"] = "Checkpoint".into();
        assert!(
            version_at(&checkpoint.to_string())
                .unwrap_err()
                .contains("LoRA")
        );
        let mut locon = sample();
        locon["model"]["type"] = "LoCon".into();
        assert!(
            version_at(&locon.to_string()).is_ok(),
            "a LyCORIS is loaded as a LoRA"
        );
        let mut pickled = sample();
        pickled["files"].as_array_mut().unwrap().remove(1);
        assert!(
            version_at(&pickled.to_string())
                .unwrap_err()
                .contains("SafeTensors")
        );
        let mut unhashed = sample();
        unhashed["files"][1]["hashes"] = serde_json::json!({});
        assert!(
            version_at(&unhashed.to_string())
                .unwrap_err()
                .contains("SHA-256")
        );
        assert!(version_at("<html>").is_err());
    }

    #[test]
    fn the_latest_version_of_a_model_is_its_first() {
        let model = serde_json::json!({"id": 12345, "type": "LORA", "modelVersions": [{"id": 9}, {"id": 8}]});
        assert_eq!(latest(&model.to_string()), Ok(9));
        let empty = serde_json::json!({"id": 1, "type": "LORA", "modelVersions": []});
        assert!(latest(&empty.to_string()).is_err());
        let other =
            serde_json::json!({"id": 1, "type": "TextualInversion", "modelVersions": [{"id": 2}]});
        assert!(latest(&other.to_string()).unwrap_err().contains("LoRA"));
    }

    #[test]
    fn the_preview_is_for_all_ages_while_the_restricted_categories_are_off() {
        let images = version_at(&sample().to_string()).unwrap().images;
        assert_eq!(
            preview(&images, false).map(|image| image.level),
            Some(ALL_AGES)
        );
        assert_eq!(
            preview(&images, true).map(|image| image.level),
            Some(4),
            "the first"
        );
        assert_eq!(preview(&images[..1], false), None, "none for all ages");
        assert_eq!(preview(&[], true), None);
    }

    #[test]
    fn a_name_is_lowercase_letters_digits_and_a_few_signs() {
        assert_eq!(checked_name(" Sea-View_2.1 "), Ok("sea-view_2.1".into()));
        for wrong in [
            "",
            "-sea",
            "sea view",
            "sea:view",
            "sea>",
            "海",
            &"a".repeat(65),
        ] {
            assert!(checked_name(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_name_is_made_of_the_title_and_numbered_when_taken() {
        let free = |_: &str| false;
        assert_eq!(
            name_for("Sample Lighthouse Style [IL]", free),
            "sample_lighthouse_style_il"
        );
        assert_eq!(name_for("海の灯台", free), "lora");
        assert_eq!(name_for(&"long ".repeat(30), free).len(), 64);
        let taken = |name: &str| name == "sea" || name == "sea_2";
        assert_eq!(name_for("Sea", taken), "sea_3");
        assert!(checked_name(&name_for("--Sea--", free)).is_ok());
    }

    #[test]
    fn the_key_goes_to_civitai_alone() {
        for url in [
            "https://civitai.com/api/download/models/1",
            "https://civitai.red/api/v1/models/1",
            "https://www.civitai.com/x",
        ] {
            assert!(takes_key(url), "{url}");
        }
        for url in [
            "http://civitai.com/x",
            "https://civitai.com.example/x",
            "https://b2.example/civitai.com",
            "https://example.com/?civitai.com",
            "http://127.0.0.1:8080/x",
            "https://user@civitai.com/x",
            "https://:secret@civitai.com/x",
            "civitai.com",
        ] {
            assert!(!takes_key(url), "{url}");
        }
    }

    #[test]
    fn search_origin_accepts_civitai_sites_and_refuses_others() {
        let sites = Sites::civitai();
        assert_eq!(sites.search_origin(None), Ok(CIVITAI.into()));
        assert_eq!(sites.search_origin(Some("")), Ok(CIVITAI.into()));
        assert_eq!(sites.search_origin(Some("civitai.com")), Ok(CIVITAI.into()));
        assert_eq!(
            sites.search_origin(Some("civitai.red")),
            Ok("https://civitai.red".into())
        );
        assert_eq!(
            sites.search_origin(Some("https://civitai.red")),
            Ok("https://civitai.red".into())
        );
        for bad in [
            "evil.example",
            "http://civitai.com",
            "user@civitai.com",
            ":secret@civitai.com",
            "https://:secret@civitai.com",
            "https://:@civitai.com",
            "http://127.0.0.1:8080",
        ] {
            assert!(sites.search_origin(Some(bad)).is_err(), "{bad}");
        }
        for bad_img in [
            "https://:secret@image.civitai.com/a.png",
            "https://:@image.civitai.com/a.png",
            "https://user:secret@image.civitai.com/a.png",
            "https://user@image.civitai.com/a.png",
            "http://image.civitai.com/a.png",
        ] {
            assert!(!sites.image(bad_img), "{bad_img}");
        }
        assert!(sites.image("https://image.civitai.com/x/safe.jpeg"));
        let with_stand_in = Sites::civitai().and("http://127.0.0.1:8080");
        assert_eq!(
            with_stand_in.search_origin(Some("http://127.0.0.1:8080")),
            Ok("http://127.0.0.1:8080".into())
        );
    }

    const SAMPLE_SHA256: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn sample_search_json() -> serde_json::Value {
        serde_json::json!({
            "items": [
                {
                    "id": 100,
                    "name": "Anime Style",
                    "type": "LORA",
                    "creator": {"username": "alice"},
                    "stats": {"downloadCount": 4200},
                    "modelVersions": [
                        {
                            "id": 201,
                            "name": "v2",
                            "baseModel": "Illustrious",
                            "trainedWords": ["anime style", " "],
                            "files": [{
                                "name": "a.safetensors", "type": "Model", "sizeKB": 100.0,
                                "primary": true, "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256},
                                "downloadUrl": "https://civitai.com/api/download/models/201"
                            }],
                            "images": [
                                {"url": "https://image.civitai.com/x/nsfw.jpeg", "nsfwLevel": 4},
                                {"url": "https://image.civitai.com/x/safe.jpeg", "nsfwLevel": 1},
                                {"url": "https://evil.example/a.jpeg", "nsfwLevel": 1}
                            ]
                        },
                        {
                            "id": 202,
                            "name": "pickle-only",
                            "baseModel": "SDXL 1.0",
                            "files": [{
                                "name": "b.pt", "type": "Model", "sizeKB": 10.0,
                                "primary": true, "metadata": {"format": "PickleTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256},
                                "downloadUrl": "https://civitai.com/api/download/models/202"
                            }]
                        },
                        {
                            "id": 203,
                            "name": "too-big",
                            "baseModel": "NoobAI",
                            "files": [{
                                "name": "big.safetensors", "type": "Model",
                                "sizeKB": 5.0 * 1024.0 * 1024.0, "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256},
                                "downloadUrl": "https://civitai.com/api/download/models/203"
                            }]
                        }
                    ]
                },
                {
                    "id": 101,
                    "name": "Not a LoRA",
                    "type": "Checkpoint",
                    "modelVersions": [{
                        "id": 301, "name": "v1", "baseModel": "Illustrious",
                        "files": [{
                            "name": "c.safetensors", "type": "Model", "sizeKB": 10.0,
                            "primary": true, "metadata": {"format": "SafeTensor"},
                            "hashes": {"SHA256": SAMPLE_SHA256},
                            "downloadUrl": "https://civitai.com/api/download/models/301"
                        }]
                    }]
                }
            ],
            "metadata": {"nextCursor": "100|4200"}
        })
    }

    #[test]
    fn parse_search_extracts_installable_versions_and_filters_nsfw() {
        let payload = sample_search_json().to_string();
        let sites = Sites::civitai();
        let safe = parse_search(&payload, CIVITAI, &sites, false).unwrap();
        assert_eq!(safe.next_cursor.as_deref(), Some("100|4200"));
        assert_eq!(safe.items.len(), 1);
        assert_eq!(safe.items[0].model_id, 100);
        assert_eq!(safe.items[0].creator, "alice");
        assert_eq!(safe.items[0].downloads, 4200);
        assert_eq!(safe.items[0].versions.len(), 1);
        assert_eq!(safe.items[0].versions[0].version_id, 201);
        assert_eq!(safe.items[0].versions[0].family, Some(Family::Sdxl));
        assert_eq!(safe.items[0].versions[0].trained_words, vec!["anime style"]);
        assert_eq!(safe.items[0].versions[0].size, 102_400);
        assert_eq!(
            safe.items[0].versions[0].preview.as_deref(),
            Some("https://image.civitai.com/x/safe.jpeg")
        );

        let restricted = parse_search(&payload, CIVITAI, &sites, true).unwrap();
        assert_eq!(
            restricted.items[0].versions[0].preview.as_deref(),
            Some("https://image.civitai.com/x/nsfw.jpeg")
        );
        assert!(parse_search("not-json", CIVITAI, &sites, false).is_err());
    }

    #[test]
    fn parse_search_tolerates_null_fields_and_missing_non_primary_file_fields() {
        let payload = serde_json::json!({
            "items": [
                {
                    "id": "malformed-item-should-be-skipped",
                    "type": "LORA"
                },
                {
                    "id": 500,
                    "name": "Null Heavy LoRA",
                    "type": "LORA",
                    "creator": null,
                    "stats": {"downloadCount": null},
                    "modelVersions": [
                        {
                            "id": 501,
                            "name": "v1",
                            "baseModel": "Illustrious",
                            "trainedWords": null,
                            "files": [
                                {
                                    "type": "Training Data",
                                    "primary": null,
                                    "metadata": null,
                                    "hashes": null
                                },
                                {
                                    "name": "good.safetensors",
                                    "type": "Model",
                                    "sizeKB": 50.0,
                                    "primary": true,
                                    "metadata": {"format": "SafeTensor"},
                                    "hashes": {"SHA256": SAMPLE_SHA256, "AutoV2": null},
                                    "downloadUrl": "https://civitai.com/api/download/models/501"
                                }
                            ],
                            "images": null
                        },
                        {
                            "id": 502,
                            "name": "null-files",
                            "baseModel": "Anima",
                            "trainedWords": ["word", null, " "],
                            "files": null,
                            "images": [{"url": null, "nsfwLevel": 1}]
                        }
                    ]
                },
                {
                    "id": 503,
                    "name": "Null Versions",
                    "type": "LORA",
                    "modelVersions": null
                }
            ],
            "metadata": null
        });
        let parsed = parse_search(&payload.to_string(), CIVITAI, &Sites::civitai(), false).unwrap();
        assert_eq!(parsed.next_cursor, None);
        assert_eq!(parsed.items.len(), 1);
        assert_eq!(parsed.items[0].model_id, 500);
        assert_eq!(parsed.items[0].creator, "");
        assert_eq!(parsed.items[0].downloads, 0);
        assert_eq!(parsed.items[0].versions.len(), 1);
        assert_eq!(parsed.items[0].versions[0].version_id, 501);
        assert!(parsed.items[0].versions[0].trained_words.is_empty());
        assert_eq!(parsed.items[0].versions[0].preview, None);
    }

    #[test]
    fn parse_search_excludes_versions_missing_sha256_or_on_disallowed_download_host() {
        let payload = serde_json::json!({
            "items": [
                {
                    "id": 600,
                    "name": "Mixed Installability",
                    "type": "LORA",
                    "modelVersions": [
                        {
                            "id": 601,
                            "name": "no-sha256",
                            "baseModel": "Illustrious",
                            "files": [{
                                "name": "a.safetensors",
                                "type": "Model",
                                "sizeKB": 10.0,
                                "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {},
                                "downloadUrl": "https://civitai.com/api/download/models/601"
                            }]
                        },
                        {
                            "id": 602,
                            "name": "short-sha256",
                            "baseModel": "Illustrious",
                            "files": [{
                                "name": "b.safetensors",
                                "type": "Model",
                                "sizeKB": 10.0,
                                "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": "deadbeef"},
                                "downloadUrl": "https://civitai.com/api/download/models/602"
                            }]
                        },
                        {
                            "id": 603,
                            "name": "bad-host",
                            "baseModel": "Illustrious",
                            "files": [{
                                "name": "c.safetensors",
                                "type": "Model",
                                "sizeKB": 10.0,
                                "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256},
                                "downloadUrl": "https://evil.example/api/download/models/603"
                            }]
                        },
                        {
                            "id": 604,
                            "name": "password-userinfo-host",
                            "baseModel": "Illustrious",
                            "files": [{
                                "name": "d.safetensors",
                                "type": "Model",
                                "sizeKB": 10.0,
                                "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256},
                                "downloadUrl": "https://:secret@civitai.com/api/download/models/604"
                            }]
                        },
                        {
                            "id": 605,
                            "name": "installable",
                            "baseModel": "Anima",
                            "files": [{
                                "name": "e.safetensors",
                                "type": "Model",
                                "sizeKB": 10.0,
                                "primary": true,
                                "metadata": {"format": "SafeTensor"},
                                "hashes": {"SHA256": SAMPLE_SHA256.to_uppercase()},
                                "downloadUrl": "https://civitai.com/api/download/models/605"
                            }]
                        }
                    ]
                }
            ]
        });
        let parsed = parse_search(&payload.to_string(), CIVITAI, &Sites::civitai(), false).unwrap();
        assert_eq!(parsed.items.len(), 1);
        let ids: Vec<u64> = parsed.items[0]
            .versions
            .iter()
            .map(|ver| ver.version_id)
            .collect();
        assert_eq!(ids, vec![605]);
    }
}
