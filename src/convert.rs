//! Converting a prompt from tags into words and back with an LLM of an API like `OpenAI`'s,
//! when the user asks. What the LLM cannot keep is held back from it: the LoRAs the prompt names
//! are put back after what it wrote, and the weights of words go back onto the tags of the same
//! words (words carry none). The instructions the LLM is given are the files beside this one.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json, value::RawValue};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::prompt;

/// What a conversion turns a prompt into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum To {
    /// A paragraph of words, from tags.
    Words,
    /// Tags, from words.
    Tags,
    /// An instruction in English for a model that edits pictures, from one in any language.
    Instruction,
}

/// The instructions of a conversion into words, and into tags.
pub const TO_WORDS: &str = include_str!("convert_to_words.txt");
pub const TO_TAGS: &str = include_str!("convert_to_tags.txt");
/// The instructions of a conversion of an instruction for a model that edits pictures.
pub const TO_INSTRUCTION: &str = include_str!("convert_to_instruction.txt");

/// The longest text a conversion answers with, in characters: a longer one is no prompt.
pub const MOST: usize = 4000;

/// What of a prompt the LLM is given, and what is held back from it.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    /// The items of the prompt without their weights and its LoRAs, as the LLM is given them.
    pub sent: String,
    /// The LoRAs, as they were written, in their order.
    pub loras: Vec<String>,
    /// The words of a weight, and their weights.
    pub weights: Vec<(String, f64)>,
}

/// `prompt` as the LLM is given it, and what is held back.
#[must_use]
pub fn held(prompt: &str) -> Held {
    let mut sent = String::new();
    let mut loras = Vec::new();
    let mut weights = Vec::new();
    // whether a line break follows what was given last
    let mut broken = false;
    for raw in prompt::parse(prompt) {
        if raw.lora.is_some() {
            loras.push(raw.text);
            broken |= raw.newline;
            continue;
        }
        if !sent.is_empty() {
            sent.push_str(if broken { "\n" } else { ", " });
        }
        broken = raw.newline;
        sent.push_str(&raw.text);
        if (raw.weight - 1.0).abs() > 1e-9 {
            weights.push((raw.text, raw.weight));
        }
    }
    Held {
        sent,
        loras,
        weights,
    }
}

/// What the LLM is asked, for `POST /chat/completions`. It is its own type, and not a
/// [`Value`], for the schema in it: a model served by `llama-server` writes the keys of its
/// answer in the order the schema names them.
#[derive(Debug, Serialize)]
pub struct Body {
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    messages: Value,
    max_tokens: u32,
    temperature: f64,
    seed: u64,
    chat_template_kwargs: Value,
    response_format: Format,
}

#[derive(Debug, Serialize)]
struct Format {
    #[serde(rename = "type")]
    kind: &'static str,
    json_schema: Named,
}

#[derive(Debug, Serialize)]
struct Named {
    name: &'static str,
    strict: bool,
    schema: Box<RawValue>,
}

/// What `model` (the one the LLM serves when none) is asked to convert `sent` into `to`.
#[must_use]
pub fn body(model: Option<&str>, to: To, sent: &str) -> Body {
    let (instructions, name, schema) = match to {
        To::Words => (
            TO_WORDS,
            "words",
            r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}"#,
        ),
        To::Tags => (
            TO_TAGS,
            "tags",
            r#"{"type":"object","properties":{"tags":{"type":"array","items":{"type":"string"}}},"required":["tags"]}"#,
        ),
        To::Instruction => (
            TO_INSTRUCTION,
            "instruction",
            r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"]}"#,
        ),
    };
    Body {
        model: model.map(str::to_owned),
        messages: json!([
            {"role": "system", "content": instructions},
            {"role": "user", "content": sent},
        ]),
        max_tokens: 2048,
        temperature: 0.0,
        seed: 1,
        chat_template_kwargs: json!({"enable_thinking": false}),
        response_format: Format {
            kind: "json_schema",
            json_schema: Named {
                name,
                strict: true,
                schema: RawValue::from_string(schema.to_owned())
                    .unwrap_or_else(|_| RawValue::from_string("{}".to_owned()).unwrap_or_default()),
            },
        },
    }
}

/// `text` without the quotes around it and with its spaces evened out: one paragraph.
fn unquoted(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let quotes: &[char] = &['"', '\'', '“', '”', '「', '」', '`'];
    words.trim_matches(quotes).trim().to_owned()
}

/// What the LLM answered in `reply`, into `to`: the paragraph, or the tags.
///
/// # Errors
///
/// When the reply holds no answer of the form asked for, or one empty or too long.
pub fn read(reply: &Value, to: To) -> Result<Vec<String>, String> {
    let content = reply["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| format!("the LLM answered no text: {}", brief(&reply.to_string())))?;
    // the JSON asked for, whatever is around it: a preface, a fence
    let (Some(start), Some(end)) = (content.find('{'), content.rfind('}')) else {
        return Err(format!("the LLM answered no JSON: {}", brief(content)));
    };
    let answer: Value = content
        .get(start..=end)
        .and_then(|json| serde_json::from_str(json).ok())
        .ok_or_else(|| format!("the LLM answered broken JSON: {}", brief(content)))?;
    let read = match to {
        To::Words | To::Instruction => {
            let text = answer["text"]
                .as_str()
                .ok_or_else(|| format!("the LLM answered no text: {}", brief(content)))?;
            vec![unquoted(text)]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
        }
        To::Tags => {
            let tags = answer["tags"]
                .as_array()
                .ok_or_else(|| format!("the LLM answered no tags: {}", brief(content)))?;
            let mut read: Vec<String> = Vec::new();
            for tag in tags.iter().filter_map(Value::as_str) {
                for tag in tag.split([',', '\n']) {
                    let tag = unquoted(&tag.replace('_', " "));
                    // brackets around the whole would be read as emphasis
                    let tag = tag
                        .strip_prefix('(')
                        .and_then(|inner| inner.strip_suffix(')'))
                        .map_or(tag.clone(), |inner| inner.trim().to_owned());
                    let seen = read.iter().any(|known| known.eq_ignore_ascii_case(&tag));
                    if !tag.is_empty() && !seen {
                        read.push(tag);
                    }
                }
            }
            read
        }
    };
    if read.is_empty() {
        return Err("the LLM answered nothing".to_owned());
    }
    let length: usize = read.iter().map(|text| text.chars().count() + 2).sum();
    if length > MOST {
        return Err(format!(
            "the LLM answered {length} characters, more than a prompt of {MOST}"
        ));
    }
    Ok(read)
}

/// Whether `one` and `other` are the same words, as tags are told apart, of one thing or of
/// many (`sunflower`, `sunflowers`).
fn same_words(one: &str, other: &str) -> bool {
    let folded = crate::tags::text::fold;
    let one_of = |words: String| {
        words
            .split('_')
            .map(|word| {
                word.strip_suffix('s')
                    .filter(|stem| stem.len() > 2)
                    .unwrap_or(word)
                    .to_owned()
            })
            .collect::<Vec<_>>()
    };
    let (one, other) = (folded(one), folded(other));
    one == other || one_of(one) == one_of(other)
}

/// The beginning of `text`, to tell what was answered.
fn brief(text: &str) -> String {
    let head: String = text.chars().take(200).collect();
    if head.is_empty() {
        "(nothing)".to_owned()
    } else {
        head
    }
}

/// The prompt of what the LLM answered (`answer`, from [`read`]) into `to`, with what was
/// `held` back put back: a paragraph, with the LoRAs on the line after it; or the tags,
/// separated by commas, each of the words of a weight at that weight, then the LoRAs.
#[must_use]
pub fn restored(to: To, answer: &[String], held: &Held) -> String {
    let loras = held.loras.join(", ");
    match to {
        To::Words | To::Instruction => {
            let paragraph = answer.join(" ");
            if loras.is_empty() {
                paragraph
            } else {
                format!("{paragraph}\n{loras}")
            }
        }
        To::Tags => {
            let mut items: Vec<String> = answer
                .iter()
                .map(|tag| {
                    let weighted = held
                        .weights
                        .iter()
                        .find(|(words, _)| same_words(words, tag));
                    match weighted {
                        Some((_, weight)) => format!("({tag}:{})", prompt::short(*weight)),
                        None => tag.clone(),
                    }
                })
                .collect();
            items.extend(held.loras.iter().cloned());
            items.join(", ")
        }
    }
}

/// The LLM of the settings, which converts one prompt at a time. Clones share it.
#[derive(Clone)]
pub struct Converter {
    shared: Arc<Shared>,
}

struct Shared {
    http: reqwest::Client,
    /// Where it is asked: `/chat/completions` of the base of its API.
    url: String,
    model: Option<String>,
    key: Option<String>,
    /// How long it is waited for.
    timeout: Duration,
    /// Held while a conversion runs.
    busy: tokio::sync::Mutex<()>,
}

impl std::fmt::Debug for Converter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // the key is told nowhere
        f.debug_struct("Converter")
            .field("url", &self.shared.url)
            .finish_non_exhaustive()
    }
}

/// A prompt converted, and how long the LLM took.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Converted {
    pub text: String,
    pub to: To,
    /// How long it took, in milliseconds.
    pub elapsed: u64,
}

/// Why a prompt was not converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// Another conversion runs: one runs at a time.
    Busy,
    /// The prompt holds nothing the LLM could convert.
    Empty,
    /// The LLM could not be reached, did not answer in time, or answered what is no prompt.
    Llm(String),
}

impl Converter {
    /// The LLM of `llm`, the settings.
    ///
    /// # Errors
    ///
    /// When the HTTP client cannot be made.
    pub fn new(llm: &image_desk_config::Llm) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| format!("the HTTP client: {error}"))?;
        Ok(Self {
            shared: Arc::new(Shared {
                http,
                url: format!("{}/chat/completions", llm.url.trim_end_matches('/')),
                model: llm.model.clone(),
                key: llm.api_key.clone(),
                timeout: Duration::from_secs(u64::from(llm.timeout())),
                busy: tokio::sync::Mutex::new(()),
            }),
        })
    }

    /// `text`, a prompt, converted into `to` by the LLM, with what it cannot keep put back.
    ///
    /// # Errors
    ///
    /// [`Failed`]: another conversion runs, there is nothing to convert, or the LLM failed.
    pub async fn convert(&self, text: &str, to: To) -> Result<Converted, Failed> {
        let Ok(_running) = self.shared.busy.try_lock() else {
            return Err(Failed::Busy);
        };
        let held = held(text);
        if held.sent.trim().is_empty() {
            return Err(Failed::Empty);
        }
        let started = Instant::now();
        let shared = &self.shared;
        let mut request = shared
            .http
            .post(&shared.url)
            .timeout(shared.timeout)
            .json(&body(shared.model.as_deref(), to, &held.sent));
        if let Some(key) = &shared.key {
            request = request.bearer_auth(key);
        }
        let failed = |error: &reqwest::Error| {
            if error.is_timeout() {
                format!(
                    "the LLM did not answer in {} seconds",
                    shared.timeout.as_secs()
                )
            } else {
                format!("the LLM cannot be reached: {}", crate::whole(error))
            }
        };
        let answer = request
            .send()
            .await
            .map_err(|error| Failed::Llm(failed(&error)))?;
        let status = answer.status();
        let text = answer
            .text()
            .await
            .map_err(|error| Failed::Llm(failed(&error)))?;
        if !status.is_success() {
            return Err(Failed::Llm(format!(
                "the LLM answered HTTP {status}: {}",
                brief(&text)
            )));
        }
        let reply: Value = serde_json::from_str(&text)
            .map_err(|_| Failed::Llm(format!("the LLM answered no JSON: {}", brief(&text))))?;
        let answer = read(&reply, to).map_err(Failed::Llm)?;
        Ok(Converted {
            text: restored(to, &answer, &held),
            to,
            elapsed: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_llm_is_given_the_words_of_a_prompt_without_its_loras_or_weights() {
        let kept = held("1girl, (red hair:1.2), <lora:sea_view:0.8>, ((smile))\nblue sky");
        assert_eq!(kept.sent, "1girl, red hair, smile\nblue sky");
        assert_eq!(kept.loras, ["<lora:sea_view:0.8>"]);
        assert_eq!(kept.weights.len(), 2);
        assert_eq!(kept.weights[0], ("red hair".to_owned(), 1.2));
        assert_eq!(kept.weights[1].0, "smile");
        assert!((kept.weights[1].1 - 1.21).abs() < 1e-9);
        let plain = held("a lighthouse on a cliff");
        assert_eq!(
            (plain.sent.as_str(), plain.loras.len(), plain.weights.len()),
            ("a lighthouse on a cliff", 0, 0)
        );
    }

    #[test]
    fn the_llm_is_asked_by_the_instructions_of_the_way_with_the_schema_in_its_order() {
        let asked =
            serde_json::to_value(body(Some("sample"), To::Words, "1girl, red hair")).unwrap();
        assert_eq!(asked["model"], "sample");
        assert_eq!(
            asked["messages"][0],
            json!({"role": "system", "content": TO_WORDS})
        );
        assert_eq!(
            asked["messages"][1],
            json!({"role": "user", "content": "1girl, red hair"})
        );
        assert_eq!(asked["temperature"], 0.0);
        assert_eq!(asked["chat_template_kwargs"]["enable_thinking"], false);
        assert!(
            asked.get("reasoning_effort").is_none()
                && asked["chat_template_kwargs"]
                    .get("reasoning_effort")
                    .is_none(),
            "reasoning_effort must not be mixed with enable_thinking"
        );
        assert_eq!(
            asked["response_format"]["json_schema"]["schema"]["required"],
            json!(["text"])
        );
        let asked = serde_json::to_value(body(None, To::Tags, "a girl")).unwrap();
        assert!(asked.get("model").is_none(), "the model the LLM serves");
        assert_eq!(asked["messages"][0]["content"], TO_TAGS);
        assert_eq!(
            asked["response_format"]["json_schema"]["schema"]["properties"]["tags"]["type"],
            "array"
        );
    }

    #[test]
    fn an_instruction_is_asked_for_in_english_and_read_as_a_paragraph_with_its_pictures_kept() {
        let asked =
            serde_json::to_value(body(None, To::Instruction, "<Picture 1>の空を夜にして")).unwrap();
        assert_eq!(asked["messages"][0]["content"], TO_INSTRUCTION);
        assert_eq!(asked["messages"][1]["content"], "<Picture 1>の空を夜にして");
        assert_eq!(
            asked["response_format"]["json_schema"]["schema"]["required"],
            json!(["text"])
        );
        let answer = read(
            &reply(r#"{"text": "Change the sky of <Picture 1> to night."}"#),
            To::Instruction,
        )
        .unwrap();
        let kept = held("<Picture 1>の空を夜にして\n<lora:sea_view:0.8>");
        assert_eq!(
            restored(To::Instruction, &answer, &kept),
            "Change the sky of <Picture 1> to night.\n<lora:sea_view:0.8>"
        );
        let image_kept = held("<image1>の背景を<image2>の神社に替えて\n<lora:shrine:0.6>");
        let image_answer = read(
            &reply(
                r#"{"text": "Replace the background of <image1> with the shrine from <image2>."}"#,
            ),
            To::Instruction,
        )
        .unwrap();
        assert_eq!(
            restored(To::Instruction, &image_answer, &image_kept),
            "Replace the background of <image1> with the shrine from <image2>.\n<lora:shrine:0.6>"
        );
        let plain_kept = held("image 1の背景をimage 2の神社に替えて");
        let plain_answer = read(
            &reply(
                r#"{"text": "Replace the background of image 1 with the shrine from image 2."}"#,
            ),
            To::Instruction,
        )
        .unwrap();
        assert_eq!(
            restored(To::Instruction, &plain_answer, &plain_kept),
            "Replace the background of image 1 with the shrine from image 2."
        );
        assert!(TO_INSTRUCTION.contains("image 1"));
        assert_eq!(
            serde_json::to_value(To::Instruction).unwrap(),
            "instruction"
        );
    }

    fn reply(content: &str) -> Value {
        json!({"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})
    }

    #[test]
    fn a_paragraph_is_read_out_of_what_is_around_it() {
        let words = |content: &str| read(&reply(content), To::Words);
        let paragraph = "A girl with red hair smiles under a blue sky.";
        assert_eq!(
            words(&format!(r#"{{"text": "{paragraph}"}}"#)),
            Ok(vec![paragraph.to_owned()])
        );
        assert_eq!(
            words(&format!(
                "Here it is:\n```json\n{{\"text\": \"\\\"{paragraph}\\\"\"}}\n```"
            )),
            Ok(vec![paragraph.to_owned()]),
            "a fence, a preface and quotes"
        );
        assert_eq!(
            words(r#"{"text": "A girl.\n\nRed hair."}"#),
            Ok(vec!["A girl. Red hair.".to_owned()]),
            "one paragraph"
        );
        for broken in [
            "no JSON at all",
            r#"{"text": "  "}"#,
            r#"{"words": "x"}"#,
            "",
        ] {
            assert!(words(broken).is_err(), "{broken:?}");
        }
        let long = "a ".repeat(MOST);
        assert!(
            words(&format!(r#"{{"text": "{long}"}}"#)).is_err(),
            "too long"
        );
        assert!(read(&json!({"error": "x"}), To::Words).is_err());
    }

    #[test]
    fn tags_are_read_as_items_of_a_prompt_each_once() {
        let tags = |content: &str| read(&reply(content), To::Tags);
        assert_eq!(
            tags(
                r#"{"tags": [" 1girl ", "red_hair", "Red hair", "smile, blue sky", "(outdoors)", "", "akagi (kancolle)"]}"#
            ),
            Ok(vec![
                "1girl".to_owned(),
                "red hair".to_owned(),
                "smile".to_owned(),
                "blue sky".to_owned(),
                "outdoors".to_owned(),
                "akagi (kancolle)".to_owned(),
            ])
        );
        assert!(tags(r#"{"tags": []}"#).is_err(), "none");
        assert!(tags(r#"{"tags": "1girl"}"#).is_err(), "not a list");
    }

    #[test]
    fn what_was_held_back_is_put_back_after_the_answer() {
        let kept = held("1girl, (red hair:1.2), <lora:sea_view:0.8>, smile, <lora:b>");
        let words = restored(
            To::Words,
            &["A girl with red hair smiles.".to_owned()],
            &kept,
        );
        assert_eq!(
            words,
            "A girl with red hair smiles.\n<lora:sea_view:0.8>, <lora:b>"
        );
        let tags: Vec<String> = ["1girl", "Red Hair", "smile", "beach"]
            .map(str::to_owned)
            .to_vec();
        let tagged = restored(To::Tags, &tags, &kept);
        assert_eq!(
            tagged,
            "1girl, (Red Hair:1.2), smile, beach, <lora:sea_view:0.8>, <lora:b>"
        );
        // read back as the prompt it is
        let items = prompt::parse(&tagged);
        assert!((items[1].weight - 1.2).abs() < 1e-9);
        assert!(items[4].lora.is_some());
        assert_eq!(
            restored(To::Words, &["A sky.".to_owned()], &held_plain()),
            "A sky."
        );
    }

    #[test]
    fn a_weight_goes_back_onto_the_tag_of_the_same_words_one_or_many() {
        let kept = held("a bicycle by (sunflowers:1.2) and (an old fence:0.8)");
        let tags: Vec<String> = ["bicycle", "sunflower", "fence"]
            .map(str::to_owned)
            .to_vec();
        assert_eq!(
            restored(To::Tags, &tags, &kept),
            "bicycle, (sunflower:1.2), fence",
            "other words are no tag of the weight"
        );
    }

    fn held_plain() -> Held {
        held("blue sky")
    }
}
