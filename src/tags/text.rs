//! The forms words are compared in: what a tag, its Japanese name and its reading are folded to
//! when they are indexed, and what is typed is folded to when it is looked up, so that the same
//! word written in other ways meets itself.

/// The long-vowel mark, which folding leaves out: `スカート` and `すかあと` are both typed.
const LONG_VOWEL: char = 'ー';

/// `text` as it is compared: lowercase, full-width letters and digits as ASCII, katakana as
/// hiragana, without the long-vowel mark, ぢ and づ as じ and ず, and spaces as `_`.
#[must_use]
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.trim().chars() {
        let c = match c {
            // full-width ASCII, and the ideographic space
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        };
        match hiragana_of(c) {
            LONG_VOWEL => {}
            'ぢ' => folded.push('じ'),
            'づ' => folded.push('ず'),
            c if c.is_whitespace() => folded.push('_'),
            c => folded.extend(c.to_lowercase()),
        }
    }
    folded
}

/// `folded` without the separators of the words of a tag (`_` and `-`): `long_hair` and
/// `t-shirt` as `longhair` and `tshirt`.
#[must_use]
pub fn compact(folded: &str) -> String {
    folded.chars().filter(|c| !matches!(c, '_' | '-')).collect()
}

/// `text` with its katakana as hiragana, and nothing else changed.
#[must_use]
pub fn hiragana(text: &str) -> String {
    text.chars().map(hiragana_of).collect()
}

/// The hiragana of a katakana `c`, or `c`.
fn hiragana_of(c: char) -> char {
    match c {
        // ァ to ヶ, which hiragana has as well
        '\u{30a1}'..='\u{30f6}' => char::from_u32(u32::from(c) - 0x60).unwrap_or(c),
        _ => c,
    }
}

/// Whether `c` is a kana (either kind) or the long-vowel mark.
#[must_use]
pub fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{309d}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{30fc}'..='\u{30ff}')
}

/// Whether `c` is a kanji.
#[must_use]
pub fn is_kanji(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{3007}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2ffff}')
}

/// Whether `text` has anything Japanese in it: a kana or a kanji.
#[must_use]
pub fn is_japanese(text: &str) -> bool {
    text.chars().any(|c| is_kana(c) || is_kanji(c))
}

/// The syllables of romaji, as IMEs read them: what is typed, and its kana (folded).
const SYLLABLES: &[(&str, &str)] = &[
    ("a", "あ"),
    ("i", "い"),
    ("u", "う"),
    ("e", "え"),
    ("o", "お"),
    ("ka", "か"),
    ("ki", "き"),
    ("ku", "く"),
    ("ke", "け"),
    ("ko", "こ"),
    ("kya", "きゃ"),
    ("kyi", "きぃ"),
    ("kyu", "きゅ"),
    ("kye", "きぇ"),
    ("kyo", "きょ"),
    ("ga", "が"),
    ("gi", "ぎ"),
    ("gu", "ぐ"),
    ("ge", "げ"),
    ("go", "ご"),
    ("gya", "ぎゃ"),
    ("gyi", "ぎぃ"),
    ("gyu", "ぎゅ"),
    ("gye", "ぎぇ"),
    ("gyo", "ぎょ"),
    ("sa", "さ"),
    ("si", "し"),
    ("su", "す"),
    ("se", "せ"),
    ("so", "そ"),
    ("sha", "しゃ"),
    ("shi", "し"),
    ("shu", "しゅ"),
    ("she", "しぇ"),
    ("sho", "しょ"),
    ("sya", "しゃ"),
    ("syi", "しぃ"),
    ("syu", "しゅ"),
    ("sye", "しぇ"),
    ("syo", "しょ"),
    ("za", "ざ"),
    ("zi", "じ"),
    ("zu", "ず"),
    ("ze", "ぜ"),
    ("zo", "ぞ"),
    ("zya", "じゃ"),
    ("zyi", "じぃ"),
    ("zyu", "じゅ"),
    ("zye", "じぇ"),
    ("zyo", "じょ"),
    ("ja", "じゃ"),
    ("ji", "じ"),
    ("ju", "じゅ"),
    ("je", "じぇ"),
    ("jo", "じょ"),
    ("jya", "じゃ"),
    ("jyi", "じぃ"),
    ("jyu", "じゅ"),
    ("jye", "じぇ"),
    ("jyo", "じょ"),
    ("ta", "た"),
    ("ti", "ち"),
    ("tu", "つ"),
    ("te", "て"),
    ("to", "と"),
    ("tya", "ちゃ"),
    ("tyi", "ちぃ"),
    ("tyu", "ちゅ"),
    ("tye", "ちぇ"),
    ("tyo", "ちょ"),
    ("tsa", "つぁ"),
    ("tsi", "つぃ"),
    ("tsu", "つ"),
    ("tse", "つぇ"),
    ("tso", "つぉ"),
    ("tha", "てゃ"),
    ("thi", "てぃ"),
    ("thu", "てゅ"),
    ("the", "てぇ"),
    ("tho", "てょ"),
    ("twu", "とぅ"),
    ("ca", "か"),
    ("ci", "し"),
    ("cu", "く"),
    ("ce", "せ"),
    ("co", "こ"),
    ("cha", "ちゃ"),
    ("chi", "ち"),
    ("chu", "ちゅ"),
    ("che", "ちぇ"),
    ("cho", "ちょ"),
    ("cya", "ちゃ"),
    ("cyi", "ちぃ"),
    ("cyu", "ちゅ"),
    ("cye", "ちぇ"),
    ("cyo", "ちょ"),
    ("da", "だ"),
    ("di", "じ"),
    ("du", "ず"),
    ("de", "で"),
    ("do", "ど"),
    ("dya", "じゃ"),
    ("dyi", "じぃ"),
    ("dyu", "じゅ"),
    ("dye", "じぇ"),
    ("dyo", "じょ"),
    ("dha", "でゃ"),
    ("dhi", "でぃ"),
    ("dhu", "でゅ"),
    ("dhe", "でぇ"),
    ("dho", "でょ"),
    ("dwu", "どぅ"),
    ("na", "な"),
    ("ni", "に"),
    ("nu", "ぬ"),
    ("ne", "ね"),
    ("no", "の"),
    ("nya", "にゃ"),
    ("nyi", "にぃ"),
    ("nyu", "にゅ"),
    ("nye", "にぇ"),
    ("nyo", "にょ"),
    ("nn", "ん"),
    ("n'", "ん"),
    ("ha", "は"),
    ("hi", "ひ"),
    ("hu", "ふ"),
    ("he", "へ"),
    ("ho", "ほ"),
    ("hya", "ひゃ"),
    ("hyi", "ひぃ"),
    ("hyu", "ひゅ"),
    ("hye", "ひぇ"),
    ("hyo", "ひょ"),
    ("fa", "ふぁ"),
    ("fi", "ふぃ"),
    ("fu", "ふ"),
    ("fe", "ふぇ"),
    ("fo", "ふぉ"),
    ("fya", "ふゃ"),
    ("fyu", "ふゅ"),
    ("fyo", "ふょ"),
    ("ba", "ば"),
    ("bi", "び"),
    ("bu", "ぶ"),
    ("be", "べ"),
    ("bo", "ぼ"),
    ("bya", "びゃ"),
    ("byi", "びぃ"),
    ("byu", "びゅ"),
    ("bye", "びぇ"),
    ("byo", "びょ"),
    ("pa", "ぱ"),
    ("pi", "ぴ"),
    ("pu", "ぷ"),
    ("pe", "ぺ"),
    ("po", "ぽ"),
    ("pya", "ぴゃ"),
    ("pyi", "ぴぃ"),
    ("pyu", "ぴゅ"),
    ("pye", "ぴぇ"),
    ("pyo", "ぴょ"),
    ("ma", "ま"),
    ("mi", "み"),
    ("mu", "む"),
    ("me", "め"),
    ("mo", "も"),
    ("mya", "みゃ"),
    ("myi", "みぃ"),
    ("myu", "みゅ"),
    ("mye", "みぇ"),
    ("myo", "みょ"),
    ("ya", "や"),
    ("yu", "ゆ"),
    ("ye", "いぇ"),
    ("yo", "よ"),
    ("ra", "ら"),
    ("ri", "り"),
    ("ru", "る"),
    ("re", "れ"),
    ("ro", "ろ"),
    ("rya", "りゃ"),
    ("ryi", "りぃ"),
    ("ryu", "りゅ"),
    ("rye", "りぇ"),
    ("ryo", "りょ"),
    ("wa", "わ"),
    ("wi", "うぃ"),
    ("wu", "う"),
    ("we", "うぇ"),
    ("wo", "を"),
    ("va", "ゔぁ"),
    ("vi", "ゔぃ"),
    ("vu", "ゔ"),
    ("ve", "ゔぇ"),
    ("vo", "ゔぉ"),
    ("qa", "くぁ"),
    ("qi", "くぃ"),
    ("qu", "く"),
    ("qe", "くぇ"),
    ("qo", "くぉ"),
    ("la", "ぁ"),
    ("li", "ぃ"),
    ("lu", "ぅ"),
    ("le", "ぇ"),
    ("lo", "ぉ"),
    ("lya", "ゃ"),
    ("lyu", "ゅ"),
    ("lyo", "ょ"),
    ("ltu", "っ"),
    ("ltsu", "っ"),
    ("lwa", "ゎ"),
    ("xa", "ぁ"),
    ("xi", "ぃ"),
    ("xu", "ぅ"),
    ("xe", "ぇ"),
    ("xo", "ぉ"),
    ("xya", "ゃ"),
    ("xyu", "ゅ"),
    ("xyo", "ょ"),
    ("xtu", "っ"),
    ("xtsu", "っ"),
    ("xwa", "ゎ"),
    ("xn", "ん"),
];

/// The longest syllable, in letters.
const LONGEST: usize = 4;

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'i' | b'u' | b'e' | b'o')
}

/// The folded kana that `typed`, folded romaji, can be the beginning of, or `None` when it is
/// not romaji. Hepburn and the kunrei forms both count (`shi` and `si`, `tsu` and `tu`, `fu` and
/// `hu`, `ji` and `zi`, `sha` and `sya`), `n` stands for ん before a consonant and `m` before b
/// and p, and a doubled consonant for っ. What a letter left at the end can still become is
/// each a beginning of its own: `akag` is あかが, あかぎ, あかぐ, あかげ and あかご.
#[must_use]
pub fn kana(typed: &str) -> Option<Vec<String>> {
    let letters = typed.as_bytes();
    if letters.is_empty()
        || !letters
            .iter()
            .all(|c| c.is_ascii_lowercase() || matches!(c, b'\'' | b'-'))
    {
        return None;
    }
    let mut read = String::new();
    let mut at = 0;
    while at < letters.len() {
        let rest = &letters[at..];
        let (this, next, after) = (rest[0], rest.get(1).copied(), rest.get(2).copied());
        // the long-vowel mark, and an apostrophe that ends no n
        if matches!(this, b'-' | b'\'') {
            at += 1;
            continue;
        }
        // ん before what begins another syllable: n before a consonant, nn before a vowel
        // (konnichiha), m before b and p (kampai)
        let syllabic_n = match (this, next) {
            (b'n', Some(b'n')) => after.is_some_and(|c| is_vowel(c) || c == b'y'),
            (b'n', Some(c)) => !is_vowel(c) && !matches!(c, b'y' | b'\''),
            (b'm', Some(b'b' | b'p')) => true,
            _ => false,
        };
        if syllabic_n {
            read.push('ん');
            at += 1;
            continue;
        }
        // a doubled consonant, and the t of tch (matcha)
        let doubled = match next {
            Some(c) => {
                (c == this && !is_vowel(this) && this != b'n') || (this == b't' && c == b'c')
            }
            None => false,
        };
        if doubled {
            read.push('っ');
            at += 1;
            continue;
        }
        let longest = rest.len().min(LONGEST);
        let syllable = (1..=longest).rev().find_map(|length| {
            let letters = std::str::from_utf8(&rest[..length]).ok()?;
            SYLLABLES
                .iter()
                .find(|(typed, _)| *typed == letters)
                .map(|(_, kana)| (length, *kana))
        });
        match syllable {
            Some((length, kana)) => {
                read.push_str(kana);
                at += length;
            }
            None => return pending(&read, rest),
        }
    }
    Some(vec![read])
}

/// The beginnings `read` and what `rest`, the letters left at the end, can still become.
fn pending(read: &str, rest: &[u8]) -> Option<Vec<String>> {
    let rest = std::str::from_utf8(rest).ok()?;
    let mut firsts: Vec<char> = SYLLABLES
        .iter()
        .filter(|(typed, _)| typed.len() > rest.len() && typed.starts_with(rest))
        .filter_map(|(_, kana)| kana.chars().next())
        .collect();
    if firsts.is_empty() {
        return None;
    }
    // a consonant alone may be doubled yet
    if rest.len() == 1 && rest != "n" {
        firsts.push('っ');
    }
    let mut forms: Vec<String> = firsts
        .into_iter()
        .map(|first| format!("{read}{first}"))
        .collect();
    forms.sort();
    forms.dedup();
    Some(forms)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(mut forms: Vec<String>) -> Vec<String> {
        forms.sort();
        forms
    }

    #[test]
    fn folding_lowers_letters_and_joins_words_with_underscores() {
        assert_eq!(fold("Long Hair"), "long_hair");
        assert_eq!(fold("  red hair "), "red_hair", "the ends are trimmed");
        assert_eq!(fold("ＲＥＤ　ｈａｉｒ１"), "red_hair1", "full-width forms");
        assert_eq!(fold("t-shirt"), "t-shirt", "a hyphen stays");
    }

    #[test]
    fn folding_writes_katakana_as_hiragana_without_the_long_vowel_mark() {
        assert_eq!(fold("スカート"), "すかと");
        assert_eq!(fold("ロングヘア"), "ろんぐへあ");
        assert_eq!(fold("ヴァイオリン"), "ゔぁいおりん");
        assert_eq!(fold("赤髪"), "赤髪", "kanji stay");
        assert_eq!(fold("Tシャツ"), "tしゃつ");
    }

    #[test]
    fn folding_writes_the_rare_voiced_kana_as_the_usual_ones() {
        assert_eq!(fold("はなぢ"), "はなじ");
        assert_eq!(fold("ミカヅキ"), "みかずき");
    }

    #[test]
    fn compacting_leaves_out_the_separators_of_words() {
        assert_eq!(compact("long_hair"), "longhair");
        assert_eq!(compact("t-shirt"), "tshirt");
        assert_eq!(compact("smile"), "smile");
    }

    #[test]
    fn hiragana_changes_katakana_alone() {
        assert_eq!(hiragana("アカガミ"), "あかがみ");
        assert_eq!(
            hiragana("スカート"),
            "すかーと",
            "the long-vowel mark stays"
        );
        assert_eq!(hiragana("赤いTシャツ"), "赤いTしゃつ");
    }

    #[test]
    fn kana_kanji_and_the_rest_are_told_apart() {
        assert!(is_kana('あ') && is_kana('ア') && is_kana('ー') && is_kana('ゔ'));
        assert!(!is_kana('赤') && !is_kana('a') && !is_kana('・'));
        assert!(is_kanji('赤') && is_kanji('髪') && is_kanji('々'));
        assert!(!is_kanji('あ') && !is_kanji('A'));
        assert!(is_japanese("Tシャツ") && is_japanese("猫") && !is_japanese("cat_ears"));
    }

    #[test]
    fn whole_syllables_are_read_as_their_kana() {
        assert_eq!(kana("akagami"), Some(vec!["あかがみ".to_owned()]));
        assert_eq!(kana("neko"), Some(vec!["ねこ".to_owned()]));
        assert_eq!(kana("kyou"), Some(vec!["きょう".to_owned()]));
        assert_eq!(kana("wo"), Some(vec!["を".to_owned()]));
    }

    #[test]
    fn hepburn_and_kunrei_spellings_read_the_same() {
        for (one, other) in [
            ("shiro", "siro"),
            ("tsuki", "tuki"),
            ("fuku", "huku"),
            ("jikan", "zikan"),
            ("shashin", "syasin"),
            ("chiisai", "tiisai"),
            ("ocha", "otya"),
            ("jamu", "zyamu"),
        ] {
            assert_eq!(kana(one), kana(other), "{one} and {other}");
        }
        assert_eq!(kana("shiro"), Some(vec!["しろ".to_owned()]));
        assert_eq!(
            kana("di"),
            Some(vec!["じ".to_owned()]),
            "ぢ is folded to じ"
        );
    }

    #[test]
    fn the_syllabic_n_is_read_in_each_of_its_spellings() {
        for typed in ["kanpai", "kampai", "kan'pai", "kannpai"] {
            assert_eq!(kana(typed), Some(vec!["かんぱい".to_owned()]), "{typed}");
        }
        assert_eq!(kana("konnichiha"), Some(vec!["こんにちは".to_owned()]));
        assert_eq!(kana("minna"), Some(vec!["みんな".to_owned()]));
        assert_eq!(kana("kin'iro"), Some(vec!["きんいろ".to_owned()]));
        assert_eq!(
            kana("hon"),
            Some(sorted(vec![
                "ほん".into(),
                "ほな".into(),
                "ほに".into(),
                "ほぬ".into(),
                "ほね".into(),
                "ほの".into(),
            ]))
        );
    }

    #[test]
    fn a_doubled_consonant_is_the_small_tsu() {
        assert_eq!(kana("kitte"), Some(vec!["きって".to_owned()]));
        assert_eq!(kana("matcha"), Some(vec!["まっちゃ".to_owned()]));
        assert_eq!(kana("zasshi"), Some(vec!["ざっし".to_owned()]));
    }

    #[test]
    fn what_is_left_at_the_end_is_each_kana_it_can_become() {
        assert_eq!(
            kana("akag"),
            Some(sorted(vec![
                "あかが".into(),
                "あかぎ".into(),
                "あかぐ".into(),
                "あかげ".into(),
                "あかご".into(),
                "あかっ".into(),
            ]))
        );
        assert_eq!(kana("sh"), Some(vec!["し".to_owned()]));
        assert_eq!(kana("ky"), Some(vec!["き".to_owned()]));
        assert_eq!(kana("ts"), Some(vec!["つ".to_owned()]));
        assert_eq!(kana("ch"), Some(vec!["ち".to_owned()]));
        assert_eq!(kana("j"), Some(sorted(vec!["じ".into(), "っ".into()])));
    }

    #[test]
    fn a_hyphen_is_the_long_vowel_mark_which_folding_leaves_out() {
        assert_eq!(kana("suka-to"), Some(vec!["すかと".to_owned()]));
    }

    #[test]
    fn what_is_no_romaji_is_not_read() {
        for typed in ["", "red_hair", "1girl", "赤", "q1", "cat ears", "xq"] {
            assert_eq!(kana(typed), None, "{typed:?}");
        }
    }
}
