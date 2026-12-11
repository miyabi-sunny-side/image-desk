//! The one way prompts are written, and what each family of models is sent.
//!
//! A prompt is a list of items, separated by `,` or a line break. An item is a tag (`red hair`
//! or `red_hair`, a name or an alias of the dictionary), a weighted item (`(red hair:1.2)`), or
//! text that is sent as it is. Brackets weigh, as ComfyUI reads them: `(item:w)` sets the weight
//! `w` of what it holds, wherever it is, and `(item)` multiplies it by 1.1 when it is the whole
//! item. Other brackets are part of the item (`akagi (kancolle)`), as are `\(`, `\)` and `\,`.
//! Brackets deeper than [`DEEPEST`] are part of the item as well, and a prompt is [`MOST`]
//! characters at most.
//!
//! [`syntax`] holds the rules of each family in one place: how tags are written, whether the
//! weights are sent and how brackets are escaped.
use image_desk_catalog::Family;
use serde::Serialize;
use std::fmt::Write as _;

use crate::tags::restricted::Kind;

/// What the weight of an item multiplies by in `(item)`.
const EMPHASIS: f64 = 1.1;

/// How deep brackets weigh: deeper ones are text, as no prompt is written so.
pub const DEEPEST: usize = 32;

/// The most characters of a prompt (and of a prompt set, and of what a character holds).
pub const MOST: usize = 20_000;

/// Refuses `text`, written as `name`, when it is longer than [`MOST`] characters.
///
/// # Errors
///
/// Tells, with its name, how long it is.
pub fn checked(name: &str, text: &str) -> Result<(), String> {
    let length = text.chars().count();
    if length > MOST {
        return Err(format!("{name}: it is {length} characters, {MOST} at most"));
    }
    Ok(())
}

/// Normalizes a prompt item's text for duplicate comparison (lowercase, underscores as spaces,
/// collapsed ASCII whitespace).
fn normalized_tag_key(text: &str) -> String {
    text.replace('_', " ")
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Escapes prompt metacharacters in a parsed tag's literal text so it round-trips through [`parse`]
/// without turning literal brackets into weights or splitting on commas.
fn escape_tag_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '(' | ')' | ',' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Appends tags from `extra` to `base`, skipping any item already present in `base` under
/// normalized comparison (case-insensitive, `_` and space treated identically).
#[must_use]
pub fn merge_tags(base: &str, extra: &str) -> String {
    let extra_raws = parse(extra);
    if extra_raws.is_empty() {
        return base.to_owned();
    }
    let mut seen: std::collections::HashSet<String> = parse(base)
        .into_iter()
        .map(|raw| normalized_tag_key(&raw.text))
        .collect();
    let mut added = Vec::new();
    for raw in extra_raws {
        let key = normalized_tag_key(&raw.text);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        if raw.lora.is_some() {
            added.push(raw.text);
        } else {
            let escaped = escape_tag_text(&raw.text);
            if (raw.weight - 1.0).abs() > 1e-9 {
                added.push(format!("({escaped}:{})", short(raw.weight)));
            } else {
                added.push(escaped);
            }
        }
    }
    if added.is_empty() {
        return base.to_owned();
    }
    let trimmed = base.trim_end();
    if trimmed.is_empty() {
        return added.join(", ");
    }
    let sep = if trimmed.ends_with(',') { " " } else { ", " };
    format!("{trimmed}{sep}{}", added.join(", "))
}

/// An item as it was written: its text, without the escapes and the brackets that weigh it, its
/// weight, and whether a line break follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub text: String,
    pub weight: f64,
    pub newline: bool,
    /// The LoRA it names, when it is `<lora:name:strength>`.
    pub lora: Option<Named>,
}

/// A LoRA as an item names it: by its name, and at a strength when it tells one.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub name: String,
    pub strength: Option<f64>,
}

/// The items of `prompt`.
#[must_use]
pub fn parse(prompt: &str) -> Vec<Raw> {
    let mut written = Vec::new();
    let mut chars = prompt.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&next)) if matches!(next, '(' | ')' | ',' | '\\') => {
                chars.next();
                written.push((next, true));
            }
            _ => written.push((c, false)),
        }
    }
    let closings = closings(&written);
    let mut raws = Vec::new();
    walk(&written, &closings, 0..written.len(), (1.0, 0), &mut raws);
    raws
}

/// A character as it was written, and whether it was escaped.
type Written = (char, bool);

/// Where each bracket of `written` that is closed is closed, by where it opens: found once, for
/// every bracket.
fn closings(written: &[Written]) -> Vec<Option<usize>> {
    let mut closings = vec![None; written.len()];
    let mut open = Vec::new();
    for (at, (c, escaped)) in written.iter().enumerate() {
        match (c, escaped) {
            ('(', false) => open.push(at),
            (')', false) => {
                if let Some(opened) = open.pop() {
                    closings[opened] = Some(at);
                }
            }
            _ => {}
        }
    }
    closings
}

/// Adds the items of `written` in `range`, at the weight and the depth of brackets of `at`, to
/// `raws`. `closings`: as [`closings`] finds them.
fn walk(
    written: &[Written],
    closings: &[Option<usize>],
    range: std::ops::Range<usize>,
    (weight, depth): (f64, usize),
    raws: &mut Vec<Raw>,
) {
    let mut item = String::new();
    // something but spaces is written in the item
    let mut filled = false;
    let mut at = range.start;
    // what is inside the brackets being walked, and nothing after them
    let within = &written[..range.end];
    while at < range.end {
        let (c, escaped) = written[at];
        if escaped {
            item.push(c);
            filled = true;
            at += 1;
            continue;
        }
        match c {
            ',' | '\n' => {
                finish(&mut item, weight, c == '\n', raws);
                filled = false;
            }
            '<' if lora_at(within, at).is_some() => {
                if let Some((named, end)) = lora_at(within, at) {
                    // a LoRA stands alone: it ends the item before it
                    finish(&mut item, weight, false, raws);
                    filled = false;
                    raws.push(Raw {
                        text: written[at..=end].iter().map(|(c, _)| c).collect(),
                        weight,
                        newline: false,
                        lora: Some(named),
                    });
                    at = end + 1;
                    continue;
                }
            }
            '(' => {
                if let Some(end) = closings[at].filter(|_| depth < DEEPEST) {
                    let inside = &written[at + 1..end];
                    if let Some((set, colon)) = explicit(inside) {
                        // a weight set wherever it stands ends the item before it
                        finish(&mut item, weight, false, raws);
                        filled = false;
                        walk(
                            written,
                            closings,
                            at + 1..at + 1 + colon,
                            (set, depth + 1),
                            raws,
                        );
                        at = end + 1;
                        continue;
                    }
                    if !filled && blank_until_separator(&within[end + 1..]) {
                        walk(
                            written,
                            closings,
                            at + 1..end,
                            (weight * EMPHASIS, depth + 1),
                            raws,
                        );
                        at = end + 1;
                        continue;
                    }
                }
                item.push('(');
                filled = true;
            }
            c => {
                item.push(c);
                filled |= !c.is_whitespace();
            }
        }
        at += 1;
    }
    finish(&mut item, weight, false, raws);
}

/// The LoRA `<lora:name:strength>` written from `open` on names, and where it ends.
fn lora_at(written: &[Written], open: usize) -> Option<(Named, usize)> {
    const OPENING: &str = "<lora:";
    let begins: String = written
        .iter()
        .skip(open)
        .take(OPENING.len())
        .map(|(c, _)| c.to_ascii_lowercase())
        .collect();
    if begins != OPENING {
        return None;
    }
    let from = open + OPENING.len();
    let end = written[from..]
        .iter()
        .position(|(c, escaped)| !escaped && matches!(c, '>' | '<' | ',' | '\n'))
        .map(|at| from + at)
        .filter(|end| written[*end].0 == '>')?;
    let inside: String = written[from..end].iter().map(|(c, _)| c).collect();
    let (name, strength) = match inside.rsplit_once(':') {
        Some((name, number)) => match number_of(number.trim()) {
            Some(strength) => (name, Some(strength)),
            None => (inside.as_str(), None),
        },
        None => (inside.as_str(), None),
    };
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_whitespace) {
        return None;
    }
    Some((
        Named {
            name: name.to_owned(),
            strength,
        },
        end,
    ))
}

/// Ends the item written so far, which a line break follows when `newline`.
fn finish(item: &mut String, weight: f64, newline: bool, raws: &mut Vec<Raw>) {
    let text = item.trim();
    if text.is_empty() {
        if newline && let Some(last) = raws.last_mut() {
            last.newline = true;
        }
    } else {
        raws.push(Raw {
            text: text.to_owned(),
            weight,
            newline,
            lora: None,
        });
    }
    item.clear();
}

/// The weight `inside` brackets ends with (`:1.2`), and where its colon is.
fn explicit(inside: &[Written]) -> Option<(f64, usize)> {
    let mut depth = 0_usize;
    let mut colon = None;
    for (at, (c, escaped)) in inside.iter().enumerate() {
        match (c, escaped) {
            ('(', false) => depth += 1,
            (')', false) => depth = depth.saturating_sub(1),
            (':', false) if depth == 0 => colon = Some(at),
            _ => {}
        }
    }
    let colon = colon?;
    let number: String = inside[colon + 1..].iter().map(|(c, _)| c).collect();
    number_of(number.trim()).map(|weight| (weight, colon))
}

/// `text` as a number written with digits and a point alone.
fn number_of(text: &str) -> Option<f64> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let only_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if (whole.is_empty() && part.is_empty()) || !only_digits(whole) || !only_digits(part) {
        return None;
    }
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// Whether nothing but spaces is written before the next separator.
fn blank_until_separator(written: &[Written]) -> bool {
    written
        .iter()
        .take_while(|(c, escaped)| *escaped || !matches!(c, ',' | '\n'))
        .all(|(c, escaped)| !escaped && c.is_whitespace())
}

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Is {
    /// A tag of the dictionary, or the user's own.
    Tag,
    /// Text sent as it is.
    Text,
    /// A LoRA the model is drawn with, which is not sent as text.
    Lora,
}

/// Why a LoRA an item names cannot be drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// No LoRA has the name.
    Missing,
    /// Its file is not fetched yet, or its fetch failed.
    NotReady,
    /// Its family is not known: the user is to choose it.
    Undecided,
    /// It is made for another family of models.
    OtherFamily,
    /// The strength written is beyond what a LoRA is drawn at.
    Strength,
}

/// An item of a prompt, as the page is told of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub kind: Is,
    /// What was written.
    pub text: String,
    /// The name of the tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its type.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind_of_tag: Option<Kind>,
    pub weight: f64,
    /// A line break follows it.
    #[serde(rename = "break")]
    pub newline: bool,
    /// The strength a LoRA is drawn at.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    /// Why the LoRA cannot be drawn with, if it cannot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Problem>,
    /// The tag that text is an alias of: it is sent as written, and becomes the tag only when
    /// the tag is chosen from the completion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias_of: Option<String>,
}

/// What the dictionary knows what was written as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    /// The name of a tag, with its type.
    Tag(String, Kind),
    /// Only an alias of the tag of this name.
    Alias(String),
}

/// The items of `raws`: a tag where `resolve` knows what was written as the name of one, and
/// text elsewhere, which tells the tag it is an alias of.
#[must_use]
pub fn items(raws: Vec<Raw>, mut resolve: impl FnMut(&str) -> Option<Known>) -> Vec<Item> {
    raws.into_iter()
        .map(|raw| {
            if let Some(named) = raw.lora {
                return Item {
                    kind: Is::Lora,
                    text: raw.text,
                    name: Some(named.name),
                    kind_of_tag: None,
                    weight: 1.0,
                    newline: raw.newline,
                    strength: named.strength,
                    problem: None,
                    alias_of: None,
                };
            }
            let (kind, name, kind_of_tag, alias_of) = match resolve(&raw.text) {
                Some(Known::Tag(name, kind)) => (Is::Tag, Some(name), Some(kind), None),
                Some(Known::Alias(name)) => (Is::Text, None, None, Some(name)),
                None => (Is::Text, None, None, None),
            };
            Item {
                kind,
                text: raw.text,
                name,
                kind_of_tag,
                weight: raw.weight,
                newline: raw.newline,
                strength: None,
                problem: None,
                alias_of,
            }
        })
        .collect()
}

/// How a family of models is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syntax {
    /// The text encoder reads weights, `(text:w)`: brackets meant as text are escaped. Where it
    /// does not, the weights are left out.
    pub weights: bool,
    /// An artist is written `@name`.
    pub artist_at: bool,
    /// A score tag keeps its underscores (`score_9`); other tags are written with spaces.
    pub score_underscores: bool,
    /// How the prompt names the pictures it is given, for a family that takes them: a tag of
    /// a picture written either way is written so.
    pub pictures: Option<Pictures>,
    /// What the family is prompted with, as its models were taught.
    pub prompted: Prompted,
}

/// What a family of models is prompted with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompted {
    /// Tags, as Danbooru writes them.
    Tags,
    /// Words: a description.
    Words,
}

/// How a prompt names the pictures a model is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pictures {
    /// `<Picture 1>`, `<Picture 2>`, ...
    Picture,
    /// `<image1>`, `<image2>`, ...
    Image,
    /// `image 1`, `image 2`, ...
    PlainImage,
}

/// Whether `text` is already a valid non-empty JSON object (such as Ideogram 4.6's
/// `{"instruction_caption": ...}` or `{"high_level_description": ...}`), which should be
/// sent verbatim to `CLIPTextEncode` without passing through `Ideogram46MagicPrompt`.
#[must_use]
pub fn is_structured_json(text: &str) -> bool {
    let trimmed = text.trim();
    trimmed.starts_with('{')
        && serde_json::from_str::<serde_json::Value>(trimmed)
            .is_ok_and(|value| value.as_object().is_some_and(|map| !map.is_empty()))
}

/// The rules of `family`. See the README (Prompts) for where each comes from.
#[must_use]
pub fn syntax(family: Family) -> Syntax {
    match family {
        // CLIP L and G, which ComfyUI weighs (comfy/sd1_clip.py, token_weights); Danbooru tags
        // with spaces, as the cards of Illustrious XL write them; Pony's score tags keep their
        // underscores
        Family::Sdxl => Syntax {
            weights: true,
            artist_at: false,
            score_underscores: true,
            pictures: None,
            prompted: Prompted::Tags,
        },
        // the card of Anima: lowercase tags with spaces but for the score tags, an artist
        // prefixed with @, and weights that work (ComfyUI scales the output of its LLM adapter
        // by the weights of the T5 tokens: comfy/ldm/anima/model.py)
        Family::Anima => Syntax {
            weights: true,
            artist_at: true,
            score_underscores: true,
            pictures: None,
            prompted: Prompted::Tags,
        },
        // Qwen3-VL, whose tokenizer ComfyUI runs with disable_weights (text_encoders/qwen3vl.py):
        // a weight would be sent as text; the model is prompted in natural language
        Family::Krea2 => Syntax {
            weights: false,
            artist_at: false,
            score_underscores: false,
            pictures: None,
            prompted: Prompted::Words,
        },
        // Qwen3.5, with disable_weights as well (text_encoders/qwen35.py); its user guide writes
        // tag sequences as Anima does (`@foo bar`)
        Family::MossImage => Syntax {
            weights: false,
            artist_at: true,
            score_underscores: true,
            pictures: None,
            prompted: Prompted::Tags,
        },
        // Qwen3-VL in the minimax tokenizer, with disable_weights (text_encoders/minimax.py),
        // which labels the pictures `<Picture n>` as the nodes' descriptions name them
        Family::MinimaxH3Image | Family::PH3Image => Syntax {
            weights: false,
            artist_at: false,
            score_underscores: false,
            pictures: Some(Pictures::Picture),
            prompted: Prompted::Words,
        },
        // Qwen3-VL with disable_weights (text_encoders/qwen_image21.py), which names the
        // pictures `<image1>`, `<image2>`, ... before the prompt
        Family::QwenImage21 => Syntax {
            weights: false,
            artist_at: false,
            score_underscores: false,
            pictures: Some(Pictures::Image),
            prompted: Prompted::Words,
        },
        // Qwen3-VL with disable_weights (text_encoders/ideogram4.py); Ideogram 4.6 refers to
        // reference images as `image 1`, `image 2`, ... in natural language or structured JSON
        Family::Ideogram46 => Syntax {
            weights: false,
            artist_at: false,
            score_underscores: false,
            pictures: Some(Pictures::PlainImage),
            prompted: Prompted::Words,
        },
    }
}

fn write_picture_tag(out: &mut String, number: &str, form: Pictures) {
    let _ = match form {
        Pictures::Picture => write!(out, "<Picture {number}>"),
        Pictures::Image => write!(out, "<image{number}>"),
        Pictures::PlainImage => write!(out, "image {number}"),
    };
}

/// Matches a bare `image N` reference at the start of `rest` (not preceded by an ASCII word char
/// or `<`, and not followed by an ASCII word char or `>`). Returns `(number, consumed_bytes)`.
fn bare_image_tag(prev: Option<char>, rest: &str) -> Option<(&str, usize)> {
    if prev.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '<')) {
        return None;
    }
    let head = rest.get(..5)?;
    if !head.eq_ignore_ascii_case("image") {
        return None;
    }
    let after = &rest[5..];
    let spaces = after.bytes().take_while(|&b| b == b' ').count();
    if spaces == 0 {
        return None;
    }
    let digits = after[spaces..]
        .bytes()
        .take_while(u8::is_ascii_digit)
        .count();
    if digits == 0 {
        return None;
    }
    let end = 5 + spaces + digits;
    if rest[end..]
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '>'))
    {
        return None;
    }
    Some((&rest[5 + spaces..end], end))
}

/// `text` with each tag of a picture (`<Picture 2>`, `<image2>`, or bare `image 2` in any case)
/// written as `form` names it.
#[must_use]
pub fn picture_tags(text: &str, form: Pictures) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        if rest.starts_with('<') {
            let named = ["picture", "image"].iter().find_map(|word| {
                let after = rest.get(1..=word.len())?;
                after
                    .eq_ignore_ascii_case(word)
                    .then(|| &rest[1 + word.len()..])
            });
            let tag = named.and_then(|after| {
                let digits_at = after.len() - after.trim_start_matches(' ').len();
                let digits = after[digits_at..]
                    .bytes()
                    .take_while(u8::is_ascii_digit)
                    .count();
                let end = digits_at + digits;
                (digits > 0 && after[end..].starts_with('>'))
                    .then(|| (&after[digits_at..end], rest.len() - after.len() + end + 1))
            });
            if let Some((number, length)) = tag {
                write_picture_tag(&mut out, number, form);
                at += length;
                continue;
            }
        } else if rest.as_bytes()[0].eq_ignore_ascii_case(&b'i')
            && let Some((number, length)) = bare_image_tag(text[..at].chars().next_back(), rest)
        {
            write_picture_tag(&mut out, number, form);
            at += length;
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        out.push(ch);
        at += ch.len_utf8();
    }
    out
}

/// What `items` are sent to a model of `family` as.
#[must_use]
pub fn format(items: &[Item], family: Family) -> String {
    let syntax = syntax(family);
    let mut sent = String::new();
    // whether a line break follows what was sent last
    let mut broken = false;
    let mut first = true;
    for item in items {
        if item.kind == Is::Lora {
            broken |= item.newline;
            continue;
        }
        if !first {
            sent.push_str(if broken { "\n" } else { ", " });
        }
        first = false;
        broken = item.newline;
        let mut text = match (&item.name, item.kind_of_tag) {
            (Some(name), Some(kind)) => tag(name, kind, syntax),
            _ => item.text.clone(),
        };
        if syntax.weights {
            text = text.replace('(', "\\(").replace(')', "\\)");
        }
        if let Some(form) = syntax.pictures {
            text = picture_tags(&text, form);
        }
        if syntax.weights && (item.weight - 1.0).abs() > 1e-9 {
            let _ = write!(sent, "({text}:{})", short(item.weight));
        } else {
            sent.push_str(&text);
        }
    }
    sent
}

/// The tag `name` of `kind` as `syntax` writes it.
fn tag(name: &str, kind: Kind, syntax: Syntax) -> String {
    let score = name.strip_prefix("score_").is_some_and(|rest| {
        rest.split('_')
            .next()
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    let written = if score && syntax.score_underscores {
        name.to_owned()
    } else {
        name.replace('_', " ")
    };
    if kind == Kind::Artist && syntax.artist_at {
        format!("@{written}")
    } else {
        written
    }
}

/// `weight` with at most three decimals, and none it does not need.
/// `weight` written short: at most three decimals, and no trailing zero.
#[must_use]
pub fn short(weight: f64) -> String {
    let fixed = format!("{weight:.3}");
    fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// What to write for an item of `text` alone, at the weight of 1: `text`, with the escapes it
/// needs.
#[must_use]
pub fn quote(text: &str) -> String {
    let alone = [Raw {
        text: text.to_owned(),
        weight: 1.0,
        newline: false,
        lora: None,
    }];
    if parse(text) == alone {
        return text.to_owned();
    }
    let mut quoted = String::with_capacity(text.len() + 4);
    for c in text.chars() {
        if matches!(c, '(' | ')' | ',' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(text: &str, weight: f64) -> Raw {
        Raw {
            text: text.into(),
            weight,
            newline: false,
            lora: None,
        }
    }

    fn lora(text: &str, name: &str, strength: Option<f64>) -> Raw {
        Raw {
            lora: Some(Named {
                name: name.into(),
                strength,
            }),
            ..raw(text, 1.0)
        }
    }

    #[test]
    fn a_lora_is_an_item_of_its_own_wherever_it_stands() {
        assert_eq!(
            parse("red hair, <lora:sea_view:0.8>, smile"),
            [
                raw("red hair", 1.0),
                lora("<lora:sea_view:0.8>", "sea_view", Some(0.8)),
                raw("smile", 1.0)
            ]
        );
        assert_eq!(
            parse("<lora:Sea_View>"),
            [lora("<lora:Sea_View>", "Sea_View", None)]
        );
        assert_eq!(
            parse("<LoRA:sea:1>"),
            [lora("<LoRA:sea:1>", "sea", Some(1.0))]
        );
        assert_eq!(
            parse("red hair <lora:a:0.5> smile"),
            [
                raw("red hair", 1.0),
                lora("<lora:a:0.5>", "a", Some(0.5)),
                raw("smile", 1.0)
            ]
        );
        assert_eq!(
            parse("<lora:a><lora:b:-0.5>"),
            [
                lora("<lora:a>", "a", None),
                lora("<lora:b:-0.5>", "b", Some(-0.5))
            ]
        );
        assert_eq!(
            parse("(<lora:a:0.7>:1.3)")[0].lora,
            Some(Named {
                name: "a".into(),
                strength: Some(0.7)
            })
        );
        assert_eq!(
            parse("<lora:re:zero>")[0].lora,
            Some(Named {
                name: "re:zero".into(),
                strength: None
            }),
            "no number after the last colon"
        );
    }

    #[test]
    fn what_is_no_lora_in_angle_brackets_is_text() {
        for text in [
            "<lora:>",
            "<lora:a b>",
            "<lora:a",
            "<lyco:a:1>",
            "a <b> c",
            "<lora::1>",
        ] {
            assert!(parse(text).iter().all(|raw| raw.lora.is_none()), "{text:?}");
        }
        assert_eq!(texts("<lora:a"), ["<lora:a"]);
    }

    #[test]
    fn a_family_is_prompted_with_tags_or_with_words() {
        use Family::{
            Anima, Ideogram46, Krea2, MinimaxH3Image, MossImage, PH3Image, QwenImage21, Sdxl,
        };
        let tags: Vec<bool> = [
            Sdxl,
            Anima,
            MossImage,
            Krea2,
            MinimaxH3Image,
            PH3Image,
            QwenImage21,
            Ideogram46,
        ]
        .into_iter()
        .map(|family| syntax(family).prompted == Prompted::Tags)
        .collect();
        assert_eq!(tags, [true, true, true, false, false, false, false, false]);
    }

    #[test]
    fn an_edit_model_is_sent_its_pictures_as_its_family_names_them() {
        assert_eq!(
            format(
                &sample("put <Picture 2> on <picture1>, (red hair:1.2)"),
                Family::QwenImage21
            ),
            "put <image2> on <image1>, red hair"
        );
        assert_eq!(
            format(&sample("put <image2> on <IMAGE 1>"), Family::PH3Image),
            "put <Picture 2> on <Picture 1>"
        );
        assert_eq!(
            format(
                &sample("<Picture 1> at night, wlop"),
                Family::MinimaxH3Image
            ),
            "<Picture 1> at night, wlop"
        );
        assert_eq!(
            format(&sample("<image1> at night"), Family::Krea2),
            "<image1> at night"
        );
        assert_eq!(
            picture_tags(
                "<picture> <image x> <image12> <Picture 0",
                Pictures::Picture
            ),
            "<picture> <image x> <Picture 12> <Picture 0"
        );
        assert_eq!(
            format(
                &sample("put <Picture 2> on <image1>, (red hair:1.2)"),
                Family::Ideogram46
            ),
            "put image 2 on image 1, red hair"
        );
        assert_eq!(
            format(
                &sample("image 1の背景をImage 2の公園に変えて"),
                Family::PH3Image
            ),
            "<Picture 1>の背景を<Picture 2>の公園に変えて"
        );
        assert_eq!(
            format(&sample("in image 1 use image 2"), Family::QwenImage21),
            "in <image1> use <image2>"
        );
        assert_eq!(
            picture_tags("preimage 1 and image 10px and <image 2", Pictures::Picture),
            "preimage 1 and image 10px and <image 2"
        );
    }

    #[test]
    fn structured_json_prompts_are_detected_only_for_non_empty_json_objects() {
        assert!(is_structured_json(
            r#"{"instruction_caption":{"high_level_instruction":"change sky"}}"#
        ));
        assert!(is_structured_json(
            "  {\n  \"high_level_description\": \"a lighthouse\"\n}\n"
        ));
        assert!(!is_structured_json("{}"));
        assert!(!is_structured_json("{\"broken\":"));
        assert!(!is_structured_json("[1, 2, 3]"));
        assert!(!is_structured_json("Change the sky of image 1 to night"));
    }

    #[test]
    fn a_lora_is_not_sent_and_the_breaks_around_it_stay() {
        let sent = format(&sample("red hair, <lora:a:0.8>, smile"), Family::Sdxl);
        assert_eq!(sent, "red hair, smile");
        let sent = format(&sample("first\n<lora:a>\nsecond"), Family::Anima);
        assert_eq!(sent, "first\nsecond");
        let sent = format(&sample("first, <lora:a>\nsecond"), Family::Anima);
        assert_eq!(sent, "first\nsecond");
        assert_eq!(format(&sample("<lora:a>"), Family::Sdxl), "");
        let item = &sample("<lora:a:0.6>")[0];
        assert_eq!(
            (item.kind, item.name.as_deref(), item.strength),
            (Is::Lora, Some("a"), Some(0.6))
        );
        let told = serde_json::to_value(item).unwrap();
        assert_eq!(told["kind"], "lora");
        assert!(told.get("problem").is_none());
    }

    fn texts(prompt: &str) -> Vec<String> {
        parse(prompt).into_iter().map(|raw| raw.text).collect()
    }

    /// The items of `prompt` with their weights, rounded.
    fn weighed(prompt: &str) -> Vec<(String, f64)> {
        parse(prompt)
            .into_iter()
            .map(|raw| (raw.text, (raw.weight * 1000.0).round() / 1000.0))
            .collect()
    }

    fn pairs(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter()
            .map(|(text, weight)| ((*text).to_owned(), *weight))
            .collect()
    }

    #[test]
    fn items_are_separated_by_commas_and_line_breaks() {
        assert_eq!(
            texts("red hair, blue eyes,smile"),
            ["red hair", "blue eyes", "smile"]
        );
        assert_eq!(
            texts(" a ,, b ,\n, c , "),
            ["a", "b", "c"],
            "empty items are dropped"
        );
        let parsed = parse("first line, a\nsecond line\r\n\nthird");
        let breaks: Vec<bool> = parsed.iter().map(|raw| raw.newline).collect();
        assert_eq!(
            texts("first line, a\nsecond line\r\n\nthird"),
            ["first line", "a", "second line", "third"]
        );
        assert_eq!(breaks, [false, true, true, false]);
        assert!(parse("a,\nb")[0].newline, "a comma and a break are a break");
        assert!(parse("").is_empty() && parse(" ,\n ").is_empty());
    }

    #[test]
    fn a_weight_is_set_by_a_number_and_emphasis_multiplies_it() {
        assert_eq!(parse("(red hair:1.2)"), [raw("red hair", 1.2)]);
        assert_eq!(parse("(red hair : 0.5 )"), [raw("red hair", 0.5)]);
        assert_eq!(parse("(red hair:2)"), [raw("red hair", 2.0)]);
        assert_eq!(parse("(red hair:.8)"), [raw("red hair", 0.8)]);
        assert_eq!(weighed("(red hair)"), pairs(&[("red hair", 1.1)]));
        assert_eq!(weighed("((red hair))"), pairs(&[("red hair", 1.21)]));
    }

    #[test]
    fn nested_brackets_weigh_as_comfyui_reads_them() {
        // a number sets the weight, emphasis multiplies what is around it
        assert_eq!(weighed("((red hair):1.5)"), pairs(&[("red hair", 1.65)]));
        assert_eq!(weighed("((red hair:1.2):1.5)"), pairs(&[("red hair", 1.2)]));
        assert_eq!(
            weighed("(red hair, (blue eyes), smile:0.8)"),
            pairs(&[("red hair", 0.8), ("blue eyes", 0.88), ("smile", 0.8)])
        );
        let parsed = parse("(a\nb:1.3), c");
        assert_eq!(
            parsed.iter().map(|raw| raw.newline).collect::<Vec<_>>(),
            [true, false, false]
        );
    }

    #[test]
    fn a_weight_inside_an_item_splits_it_where_it_stands() {
        assert_eq!(
            weighed("red (hair:1.2) style, smile"),
            pairs(&[("red", 1.0), ("hair", 1.2), ("style", 1.0), ("smile", 1.0)])
        );
    }

    #[test]
    fn brackets_inside_an_item_are_part_of_it() {
        assert_eq!(parse("akagi (kancolle)"), [raw("akagi (kancolle)", 1.0)]);
        assert_eq!(
            parse("akagi_(kancolle), smile")[0],
            raw("akagi_(kancolle)", 1.0)
        );
        assert_eq!(
            parse("(akagi (kancolle):1.2)"),
            [raw("akagi (kancolle)", 1.2)]
        );
        assert_eq!(
            weighed("(akagi_(kancolle))"),
            pairs(&[("akagi_(kancolle)", 1.1)])
        );
        assert_eq!(
            parse("(o)_(o)"),
            [raw("(o)_(o)", 1.0)],
            "not one bracket around it all"
        );
        assert_eq!(parse("(cat) on a mat"), [raw("(cat) on a mat", 1.0)]);
    }

    #[test]
    fn a_bracket_left_open_or_closing_nothing_is_text() {
        assert_eq!(texts("(red hair, blue eyes"), ["(red hair", "blue eyes"]);
        assert_eq!(texts("red hair), smile"), ["red hair)", "smile"]);
        // the bracket left open keeps the one after it from being the whole item
        assert_eq!(parse("((red hair)"), [raw("((red hair)", 1.0)]);
    }

    #[test]
    fn brackets_deeper_than_comfyui_is_ever_written_are_text() {
        let deep = format!("{}a{}", "(".repeat(20_000), ")".repeat(20_000));
        let raws = parse(&deep);
        assert_eq!(raws.len(), 1, "one item");
        let weight = EMPHASIS.powi(i32::try_from(DEEPEST).unwrap());
        assert!((raws[0].weight - weight).abs() < 1e-9, "{}", raws[0].weight);
        assert!(raws[0].text.starts_with('(') && raws[0].text.contains('a'));
        // as deep as that, they weigh as before
        let shallow = format!("{}a{}", "(".repeat(DEEPEST), ")".repeat(DEEPEST));
        assert_eq!(texts(&shallow), ["a"]);
    }

    #[test]
    fn many_brackets_left_open_or_items_with_brackets_are_read_in_time() {
        let begun = std::time::Instant::now();
        let open = "(".repeat(200_000);
        assert_eq!(texts(&open), std::slice::from_ref(&open));
        let many = format!("x{}", "(a)".repeat(70_000));
        assert_eq!(parse(&many).len(), 1);
        let weights = "(a:1.2)".repeat(30_000);
        assert_eq!(parse(&weights).len(), 30_000);
        assert!(
            begun.elapsed() < std::time::Duration::from_secs(5),
            "{:?}",
            begun.elapsed()
        );
    }

    #[test]
    fn a_prompt_longer_than_its_bound_is_refused_by_its_name() {
        assert_eq!(checked("positive", &"a".repeat(MOST)), Ok(()));
        let told = checked("negative", &"字".repeat(MOST + 1)).unwrap_err();
        assert!(
            told.starts_with("negative:") && told.contains(&MOST.to_string()),
            "{told}"
        );
    }

    #[test]
    fn escaped_brackets_and_commas_are_text() {
        assert_eq!(parse(r"\(cat\)"), [raw("(cat)", 1.0)]);
        assert_eq!(parse(r"hello\, world, smile")[0], raw("hello, world", 1.0));
        assert_eq!(parse(r"a \\ b")[0].text, r"a \ b");
        assert_eq!(
            parse(r"a \x b")[0].text,
            r"a \x b",
            "a backslash before others stays"
        );
    }

    #[test]
    fn what_is_no_number_after_a_colon_is_text() {
        assert_eq!(weighed("(x:abc)"), pairs(&[("x:abc", 1.1)]));
        assert_eq!(weighed("(x:)"), pairs(&[("x:", 1.1)]));
        assert_eq!(parse("(:d:1.2)"), [raw(":d", 1.2)]);
        assert_eq!(parse(":d, re:zero")[1], raw("re:zero", 1.0));
    }

    /// Resolves the tags of a small dictionary: `red_hair` (with the alias `redhead`), `wlop`
    /// the artist, `akagi_(kancolle)` the character and `score_9` the user's own.
    fn resolve(text: &str) -> Option<Known> {
        let folded = crate::tags::text::fold(text);
        let tag = |name: &str, kind| Some(Known::Tag(name.into(), kind));
        match folded.as_str() {
            "red_hair" => tag("red_hair", Kind::General),
            "redhead" => Some(Known::Alias("red_hair".into())),
            "wlop" => tag("wlop", Kind::Artist),
            "akagi_(kancolle)" => tag("akagi_(kancolle)", Kind::Character),
            "score_9" => tag("score_9", Kind::Custom),
            _ => None,
        }
    }

    fn sample(prompt: &str) -> Vec<Item> {
        items(parse(prompt), resolve)
    }

    #[test]
    fn a_tag_is_known_by_its_name_however_it_is_written_and_an_alias_stays_text() {
        for written in ["red hair", "red_hair", "Red Hair"] {
            let found = &sample(written)[0];
            assert_eq!(
                (found.kind, found.name.as_deref()),
                (Is::Tag, Some("red_hair")),
                "{written}"
            );
            assert_eq!(found.text, written);
            assert_eq!(found.kind_of_tag, Some(Kind::General));
        }
        let text = &sample("a lighthouse on a cliff")[0];
        assert_eq!(
            (text.kind, &text.name, &text.kind_of_tag),
            (Is::Text, &None, &None)
        );
        let weighted = &sample("(red hair:1.3)")[0];
        assert_eq!((weighted.kind, weighted.weight), (Is::Tag, 1.3));
        let alias = &sample("redhead")[0];
        assert_eq!(
            (alias.kind, &alias.name, alias.alias_of.as_deref()),
            (Is::Text, &None, Some("red_hair"))
        );
        assert_eq!(
            format(&sample("redhead, red hair"), Family::Sdxl),
            "redhead, red hair"
        );
        let told = serde_json::to_value(alias).unwrap();
        assert_eq!(told["alias_of"], "red_hair");
        assert!(
            serde_json::to_value(&sample("sky")[0])
                .unwrap()
                .get("alias_of")
                .is_none()
        );
    }

    #[test]
    fn an_item_is_told_to_the_page_by_what_it_is() {
        let told = serde_json::to_value(sample("(red hair:1.2)\nsky")).unwrap();
        assert_eq!(
            told,
            serde_json::json!([
                {"kind": "tag", "text": "red hair", "name": "red_hair", "type": "general", "weight": 1.2, "break": true},
                {"kind": "text", "text": "sky", "weight": 1.0, "break": false}
            ])
        );
    }

    const PROMPT: &str =
        "(red hair:1.2), wlop, akagi (kancolle), score_9, a lighthouse (at night)\nsecond line";

    #[test]
    fn sdxl_is_sent_tags_with_spaces_weights_and_escaped_brackets() {
        assert_eq!(
            format(&sample(PROMPT), Family::Sdxl),
            "(red hair:1.2), wlop, akagi \\(kancolle\\), score_9, a lighthouse \\(at night\\)\nsecond line"
        );
    }

    #[test]
    fn anima_is_sent_artists_with_an_at_sign_and_weights() {
        assert_eq!(
            format(&sample(PROMPT), Family::Anima),
            "(red hair:1.2), @wlop, akagi \\(kancolle\\), score_9, a lighthouse \\(at night\\)\nsecond line"
        );
    }

    #[test]
    fn krea2_is_sent_no_weights_and_brackets_as_they_are() {
        assert_eq!(
            format(&sample(PROMPT), Family::Krea2),
            "red hair, wlop, akagi (kancolle), score 9, a lighthouse (at night)\nsecond line"
        );
    }

    #[test]
    fn moss_image_is_sent_artists_with_an_at_sign_and_no_weights() {
        assert_eq!(
            format(&sample(PROMPT), Family::MossImage),
            "red hair, @wlop, akagi (kancolle), score_9, a lighthouse (at night)\nsecond line"
        );
    }

    #[test]
    fn which_families_read_weights() {
        assert!(syntax(Family::Sdxl).weights && syntax(Family::Anima).weights);
        assert!(!syntax(Family::Krea2).weights && !syntax(Family::MossImage).weights);
    }

    #[test]
    fn a_weight_is_sent_short_and_one_not_at_all() {
        let sent = format(
            &sample("((red hair)), (smile:1), (sky:0.5), ((cloud:2))"),
            Family::Sdxl,
        );
        assert_eq!(sent, "(red hair:1.21), smile, (sky:0.5), (cloud:2)");
    }

    #[test]
    fn text_without_tags_or_weights_is_sent_as_it_was_written() {
        let plain = "A lighthouse on a cliff, at dusk\nwith \"MOSI\" written on it";
        for family in [
            Family::Sdxl,
            Family::Anima,
            Family::Krea2,
            Family::MossImage,
        ] {
            assert_eq!(format(&sample(plain), family), plain, "{family:?}");
        }
    }

    #[test]
    fn what_is_quoted_is_read_back_as_one_item_of_it() {
        for text in [
            "red hair",
            "akagi (kancolle)",
            "(o)_(o)",
            "(cat)",
            ":)",
            "hello, world",
            "x (y:1.2)",
            r"back\slash",
            "((cat))",
        ] {
            let quoted = quote(text);
            assert_eq!(parse(&quoted), [raw(text, 1.0)], "{text:?} as {quoted:?}");
        }
        assert_eq!(
            quote("akagi (kancolle)"),
            "akagi (kancolle)",
            "no escapes it does not need"
        );
    }

    #[test]
    fn merge_tags_re_escapes_parentheses_and_round_trips_without_corruption() {
        let merged = merge_tags("1girl, standing", r"\(cat\), akagi \(kancolle\), standing");
        assert_eq!(
            merged, r"1girl, standing, \(cat\), akagi \(kancolle\)",
            "escaped parens are preserved without duplicating existing tags"
        );
        assert_eq!(
            parse(&merged),
            [
                raw("1girl", 1.0),
                raw("standing", 1.0),
                raw("(cat)", 1.0),
                raw("akagi (kancolle)", 1.0),
            ],
            "re-parsing merged output keeps literal parens at weight 1.0"
        );
        assert_eq!(
            format(&sample(&merged), Family::Sdxl),
            r"1girl, standing, \(cat\), akagi \(kancolle\)",
            "SDXL formatting escapes parens once without double-backslash corruption"
        );

        let weighted = merge_tags("1girl", r"(\(cat\):1.2), (akagi \(kancolle\):1.15)");
        assert_eq!(
            weighted, r"1girl, (\(cat\):1.2), (akagi \(kancolle\):1.15)",
            "weighted tags with escaped parens stay properly escaped"
        );
        assert_eq!(
            parse(&weighted),
            [
                raw("1girl", 1.0),
                raw("(cat)", 1.2),
                raw("akagi (kancolle)", 1.15),
            ],
            "weighted escaped tags keep their exact weight without turning into nested emphasis"
        );

        let special = merge_tags("1girl", r"hello\, world, a \\ b, <lora:pose_v1:0.8>");
        assert_eq!(
            parse(&special),
            [
                raw("1girl", 1.0),
                raw("hello, world", 1.0),
                raw(r"a \ b", 1.0),
                lora("<lora:pose_v1:0.8>", "pose_v1", Some(0.8)),
            ],
            "escaped commas, backslashes, and LoRA tags round-trip intact"
        );
    }
}
