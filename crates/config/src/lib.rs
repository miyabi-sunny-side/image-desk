//! The settings file of the image-desk server: YAML. A file that is missing where the server
//! looks by default leaves the defaults; a file named on the command line has to be there. The
//! server reads it as it starts, and the launcher writes into it the settings it keeps for the
//! server, with this one type, so that the two never disagree on its form.
use image_desk_catalog::is_web;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The variables of the environment the server reads as it starts, by name: the launcher sets
/// them when it starts the server.
pub mod env {
    /// The address it listens on (every interface when unset).
    pub const HOST: &str = "HOST";
    /// The port it listens on (5020 when unset).
    pub const PORT: &str = "PORT";
    /// Whether finished pictures can be handed on to video-desk.
    pub const VIDEO_DESK: &str = "IMAGE_DESK_VIDEO_DESK";
    /// Whether the restricted category dictionary is offered.
    pub const RESTRICTED_CATEGORIES: &str = "IMAGE_DESK_RESTRICTED_CATEGORIES";
}

/// The settings of the desk. Every setting has a default, so an empty file is a whole one.
/// Settings it does not know are refused, so that a mistyped one is not silently left out.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The ComfyUI the desk draws with and finds the models in.
    #[serde(default = "default_comfyui")]
    pub comfyui: String,
    /// More model catalogs, offered after the one built in: files (a relative path is read
    /// from the folder of the settings file) or http(s) addresses.
    #[serde(default)]
    pub catalogs: Vec<String>,
    /// Whether the desk has ComfyUI let go of the models it holds (`POST /free`) before it
    /// draws with a model of another family: not where a router in front of ComfyUI does so.
    #[serde(default = "yes")]
    pub manage_models: bool,
    /// The pins of the tag dictionary's sources, a file of the form of the built-in `tags.yaml`
    /// to fetch from instead of it (a relative path is read from the folder of the settings
    /// file).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_sources: Option<String>,
    /// The `models` folder of the ComfyUI the desk draws with, which the server puts the LoRA
    /// files it fetches into (a relative path is read from the folder of the settings file).
    /// Without it, no LoRA is installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comfyui_models: Option<String>,
    /// The LLM that converts a prompt of tags to words and back, when the user asks: none, and
    /// nothing is converted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub llm: Option<Llm>,
    /// More names the desk is opened by (`desk.example.ts.net`), beside this machine's name,
    /// its IP addresses and `localhost`: a request to any other name is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
}

/// An LLM of an API like `OpenAI`'s.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Llm {
    /// The base of its API, which `/chat/completions` follows (`http://host:8000/v1`).
    pub url: String,
    /// The model it is asked for, where it serves more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The key it is asked with, sent as a bearer token and told nowhere else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// How many seconds a conversion waits for it: [`LLM_TIMEOUT`] when not told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u32>,
}

/// How many seconds a conversion waits for the LLM when the settings do not say: the local
/// LLM writes a long answer in some tens of seconds.
pub const LLM_TIMEOUT: u32 = 120;

impl Llm {
    /// How many seconds a conversion waits for it.
    #[must_use]
    pub fn timeout(&self) -> u32 {
        self.timeout.unwrap_or(LLM_TIMEOUT)
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            comfyui: default_comfyui(),
            catalogs: Vec::new(),
            manage_models: true,
            tag_sources: None,
            comfyui_models: None,
            llm: None,
            hosts: Vec::new(),
        }
    }
}

const fn yes() -> bool {
    true
}

/// The ComfyUI of this machine, at the port it takes when nothing else is said.
fn default_comfyui() -> String {
    "http://127.0.0.1:8188".to_owned()
}

/// The settings `text` holds.
///
/// # Errors
///
/// Tells what in `text` is not a mapping of known settings, or which setting cannot be used.
pub fn parse(text: &str) -> Result<Config, String> {
    // a document with nothing in it is no value at all
    let config = serde_norway::from_str::<Option<Config>>(text)
        .map(Option::unwrap_or_default)
        .map_err(|error| error.to_string())?;
    if !is_web(&config.comfyui) {
        return Err(format!(
            "comfyui: {:?} is not an http or https address",
            config.comfyui
        ));
    }
    if config
        .catalogs
        .iter()
        .any(|catalog| catalog.trim().is_empty())
    {
        return Err("catalogs: an entry is empty".to_owned());
    }
    if config
        .tag_sources
        .as_ref()
        .is_some_and(|file| file.trim().is_empty() || is_web(file))
    {
        return Err("tag_sources: give the path of a file".to_owned());
    }
    if config
        .comfyui_models
        .as_ref()
        .is_some_and(|folder| folder.trim().is_empty() || is_web(folder))
    {
        return Err("comfyui_models: give the path of a folder".to_owned());
    }
    if let Some(host) = config.hosts.iter().find(|host| {
        host.is_empty()
            || !host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    }) {
        return Err(format!("hosts: {host:?} is no name of a host"));
    }
    if let Some(llm) = &config.llm {
        if !is_web(&llm.url) {
            return Err(format!(
                "llm: url {:?} is not an http or https address",
                llm.url
            ));
        }
        if llm.timeout == Some(0) {
            return Err("llm: the timeout is 0 seconds".to_owned());
        }
    }
    Ok(config)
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

/// The text of a settings file that holds `config`, each setting by name.
///
/// # Panics
///
/// Never: the settings are plain strings, lists and flags.
#[must_use]
pub fn text(config: &Config) -> String {
    serde_norway::to_string(config).expect("the settings are plain data")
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
    fn without_settings_the_desk_draws_with_the_comfyui_of_this_machine_and_its_own_catalog() {
        let config = parse("").unwrap();
        assert_eq!(config.comfyui, "http://127.0.0.1:8188");
        assert!(config.catalogs.is_empty());
    }

    #[test]
    fn the_comfyui_and_more_catalogs_are_set_by_name() {
        let config = parse(
            "comfyui: http://127.0.0.1:8187\ncatalogs:\n  - extra.yaml\n  - https://example.com/more.yaml\n",
        )
        .unwrap();
        assert_eq!(config.comfyui, "http://127.0.0.1:8187");
        assert_eq!(
            config.catalogs,
            ["extra.yaml", "https://example.com/more.yaml"]
        );
    }

    #[test]
    fn the_desk_has_comfyui_let_go_of_its_models_unless_a_router_in_front_of_it_does() {
        assert!(parse("").unwrap().manage_models, "a ComfyUI of its own");
        let config = parse("comfyui: http://127.0.0.1:8187\nmanage_models: false\n").unwrap();
        assert!(!config.manage_models);
        assert!(parse("manage_models: yes please\n").is_err());
    }

    #[test]
    fn a_comfyui_that_is_no_web_address_or_an_empty_catalog_is_refused_by_name() {
        for (text, name) in [
            ("comfyui: 127.0.0.1:8188\n", "comfyui"),
            ("comfyui: ''\n", "comfyui"),
            ("comfyui: ftp://127.0.0.1\n", "comfyui"),
            ("catalogs: ['']\n", "catalogs"),
            ("catalogs: extra.yaml\n", "catalogs"),
        ] {
            let error = parse(text).expect_err(text);
            assert!(error.contains(name), "{text:?}: {error}");
        }
    }

    #[test]
    fn the_tag_dictionary_is_fetched_as_another_file_pins_it_when_one_is_named() {
        assert_eq!(parse("").unwrap().tag_sources, None);
        let config = parse("tag_sources: mirror/tags.yaml\n").unwrap();
        assert_eq!(config.tag_sources.as_deref(), Some("mirror/tags.yaml"));
        for text in [
            "tag_sources: ''\n",
            "tag_sources: https://example.com/tags.yaml\n",
        ] {
            let error = parse(text).expect_err(text);
            assert!(error.contains("tag_sources"), "{text:?}: {error}");
        }
    }

    #[test]
    fn loras_are_installed_into_the_models_folder_of_comfyui_once_it_is_named() {
        assert_eq!(parse("").unwrap().comfyui_models, None);
        let config = parse("comfyui_models: /srv/comfyui/models\n").unwrap();
        assert_eq!(
            config.comfyui_models.as_deref(),
            Some("/srv/comfyui/models")
        );
        for text in [
            "comfyui_models: ''\n",
            "comfyui_models: https://example.com/models\n",
        ] {
            let error = parse(text).expect_err(text);
            assert!(error.contains("comfyui_models"), "{text:?}: {error}");
        }
        assert!(
            !text(&Config::default()).contains("comfyui_models"),
            "left out when unset"
        );
    }

    #[test]
    fn an_llm_converts_prompts_once_its_address_is_given() {
        assert_eq!(parse("").unwrap().llm, None);
        let config = parse(
            "llm:\n  url: http://192.168.1.10:8000/v1\n  model: sample\n  api_key: secret\n  timeout: 30\n",
        )
        .unwrap();
        assert_eq!(
            config.llm,
            Some(Llm {
                url: "http://192.168.1.10:8000/v1".into(),
                model: Some("sample".into()),
                api_key: Some("secret".into()),
                timeout: Some(30),
            })
        );
        let plain = parse("llm: {url: 'https://llm.example/v1/'}\n")
            .unwrap()
            .llm
            .unwrap();
        assert_eq!(
            (&plain.model, &plain.api_key, plain.timeout()),
            (&None, &None, LLM_TIMEOUT)
        );
        for text in [
            "llm: {url: ''}\n",
            "llm: {url: 'llm.example/v1'}\n",
            "llm: {url: 'http://a/v1', timeout: 0}\n",
            "llm: {model: sample}\n",
        ] {
            let error = parse(text).expect_err(text);
            assert!(error.contains("llm"), "{text:?}: {error}");
        }
        assert!(
            !text(&Config::default()).contains("llm"),
            "left out when unset"
        );
        assert_eq!(
            parse(&text(&config)).unwrap(),
            config,
            "written as it is read"
        );
    }

    #[test]
    fn the_names_the_desk_is_opened_by_are_added_as_names_of_hosts() {
        assert!(parse("").unwrap().hosts.is_empty());
        let config = parse("hosts: [desk.example.ts.net, my-pc]\n").unwrap();
        assert_eq!(config.hosts, ["desk.example.ts.net", "my-pc"]);
        for wrong in [
            "hosts: ['']",
            "hosts: [http://desk.example]",
            "hosts: ['desk:5020']",
            "hosts: ['a b']",
        ] {
            let error = parse(wrong).expect_err(wrong);
            assert!(error.contains("hosts"), "{wrong}: {error}");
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
    fn the_text_of_some_settings_reads_back_as_them() {
        let config = Config {
            comfyui: "http://127.0.0.1:8196".to_owned(),
            catalogs: vec![
                "extra.yaml".to_owned(),
                "C:\\Users\\you\\AppData\\Roaming\\image-desk\\catalogs\\a.yaml".to_owned(),
            ],
            manage_models: false,
            tag_sources: Some("mirror/tags.yaml".to_owned()),
            comfyui_models: Some("D:\\ComfyUI\\models".to_owned()),
            llm: Some(Llm {
                url: "http://127.0.0.1:8000/v1".to_owned(),
                model: None,
                api_key: Some("secret".to_owned()),
                timeout: None,
            }),
            hosts: vec!["desk.example.ts.net".to_owned()],
        };
        assert_eq!(parse(&text(&config)), Ok(config));
        assert!(
            !text(&Config::default()).contains("tag_sources"),
            "a setting not set is not written"
        );
        assert_eq!(parse(&text(&Config::default())), Ok(Config::default()));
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
