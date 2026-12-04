//! The one way prompts are written, and what each family of models is sent.
//!
//! A prompt is a list of items, separated by `,` or a line break. An item is a tag (`red hair`
//! or `red_hair`, a name or an alias of the dictionary), a weighted item (`(red hair:1.2)`), or
//! text that is sent as it is. Brackets weigh, as ComfyUI reads them: `(item:w)` sets the weight
//! `w` of what it holds, wherever it is, and `(item)` multiplies it by 1.1 when it is the whole
//! item. Other brackets are part of the item (`akagi (kancolle)`), as are `\(`, `\)` and `\,`.
//!
//! [`syntax`] holds the rules of each family in one place: how tags are written, whether the
//! weights are sent and how brackets are escaped.
use image_desk_catalog::Family;
use serde::Serialize;
use std::fmt::Write as _;

use crate::tags::restricted::Kind;

/// What the weight of an item multiplies by in `(item)`.
const EMPHASIS: f64 = 1.1;

/// An item as it was written: its text, without the escapes and the brackets that weigh it, its
/// weight, and whether a line break follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Raw {
    pub text: String,
    pub weight: f64,
    pub newline: bool,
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
    let mut raws = Vec::new();
    walk(&written, 1.0, &mut raws);
    raws
}

/// A character as it was written, and whether it was escaped.
type Written = (char, bool);

/// Adds the items of `written`, at `weight`, to `raws`.
fn walk(written: &[Written], weight: f64, raws: &mut Vec<Raw>) {
    let mut item = String::new();
    let mut at = 0;
    while at < written.len() {
        let (c, escaped) = written[at];
        if escaped {
            item.push(c);
            at += 1;
            continue;
        }
        match c {
            ',' => finish(&mut item, weight, false, raws),
            '\n' => finish(&mut item, weight, true, raws),
            '(' => {
                if let Some(end) = closing(written, at) {
                    let inside = &written[at + 1..end];
                    if let Some((set, colon)) = explicit(inside) {
                        // a weight set wherever it stands ends the item before it
                        finish(&mut item, weight, false, raws);
                        walk(&inside[..colon], set, raws);
                        at = end + 1;
                        continue;
                    }
                    if item.trim().is_empty() && blank_until_separator(&written[end + 1..]) {
                        walk(inside, weight * EMPHASIS, raws);
                        at = end + 1;
                        continue;
                    }
                }
                item.push('(');
            }
            c => item.push(c),
        }
        at += 1;
    }
    finish(&mut item, weight, false, raws);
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
        });
    }
    item.clear();
}

/// Where the bracket that the one at `open` opens is closed, if it is.
fn closing(written: &[Written], open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, (c, escaped)) in written.iter().enumerate().skip(open) {
        match (c, escaped) {
            ('(', false) => depth += 1,
            (')', false) => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
    }
    None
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
}

/// The items of `raws`, a tag where `resolve` finds the name and type of one by what was
/// written, and text elsewhere.
#[must_use]
pub fn items(raws: Vec<Raw>, mut resolve: impl FnMut(&str) -> Option<(String, Kind)>) -> Vec<Item> {
    raws.into_iter()
        .map(|raw| {
            let found = resolve(&raw.text);
            Item {
                kind: if found.is_some() { Is::Tag } else { Is::Text },
                text: raw.text,
                kind_of_tag: found.as_ref().map(|(_, kind)| *kind),
                name: found.map(|(name, _)| name),
                weight: raw.weight,
                newline: raw.newline,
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
        },
        // the card of Anima: lowercase tags with spaces but for the score tags, an artist
        // prefixed with @, and weights that work (ComfyUI scales the output of its LLM adapter
        // by the weights of the T5 tokens: comfy/ldm/anima/model.py)
        Family::Anima => Syntax {
            weights: true,
            artist_at: true,
            score_underscores: true,
        },
        // Qwen3-VL, whose tokenizer ComfyUI runs with disable_weights (text_encoders/qwen3vl.py):
        // a weight would be sent as text; the model is prompted in natural language
        Family::Krea2 => Syntax {
            weights: false,
            artist_at: false,
            score_underscores: false,
        },
        // Qwen3.5, with disable_weights as well (text_encoders/qwen35.py); its user guide writes
        // tag sequences as Anima does (`@foo bar`)
        Family::MossImage => Syntax {
            weights: false,
            artist_at: true,
            score_underscores: true,
        },
    }
}

/// What `items` are sent to a model of `family` as.
#[must_use]
pub fn format(items: &[Item], family: Family) -> String {
    let syntax = syntax(family);
    let mut sent = String::new();
    for (at, item) in items.iter().enumerate() {
        if at > 0 {
            sent.push_str(if items[at - 1].newline { "\n" } else { ", " });
        }
        let mut text = match (&item.name, item.kind_of_tag) {
            (Some(name), Some(kind)) => tag(name, kind, syntax),
            _ => item.text.clone(),
        };
        if syntax.weights {
            text = text.replace('(', "\\(").replace(')', "\\)");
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
fn short(weight: f64) -> String {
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
        }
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
    fn resolve(text: &str) -> Option<(String, Kind)> {
        let folded = crate::tags::text::fold(text);
        match folded.as_str() {
            "red_hair" | "redhead" => Some(("red_hair".into(), Kind::General)),
            "wlop" => Some(("wlop".into(), Kind::Artist)),
            "akagi_(kancolle)" => Some(("akagi_(kancolle)".into(), Kind::Character)),
            "score_9" => Some(("score_9".into(), Kind::Custom)),
            _ => None,
        }
    }

    fn sample(prompt: &str) -> Vec<Item> {
        items(parse(prompt), resolve)
    }

    #[test]
    fn a_tag_is_known_by_its_name_or_an_alias_however_it_is_written() {
        for written in ["red hair", "red_hair", "Red Hair", "redhead"] {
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
}
