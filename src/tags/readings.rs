//! The readings of the Japanese names of the tags, in hiragana: the morphological analyser
//! (Lindera, with the IPADIC fetched among the sources) splits a name into words and reads
//! each, and [`compose`] joins what they read.
use std::{borrow::Cow, path::Path};

use lindera::{dictionary::load_dictionary, mode::Mode, segmenter::Segmenter};

use super::text::{hiragana, is_kana, is_kanji};

/// A word of a name as the analyser found it: what is written, and how the dictionary reads it
/// when it knows the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Word<'a> {
    pub written: &'a str,
    pub read: Option<&'a str>,
}

/// The readings of a name of `words`, in hiragana, the plain one first: none when a word in
/// kanji is not known. A word in kana reads as it is written, and one of neither kana nor kanji
/// (`T` of `Tシャツ`) is left out. Where a word in kanji follows another, its first kana may be
/// voiced (rendaku: 赤髪 is あかがみ, not あかかみ); a second reading voices them all.
#[must_use]
pub fn compose(words: &[Word]) -> Vec<String> {
    let mut plain = String::new();
    let mut voiced = String::new();
    let mut before: Option<&str> = None;
    for word in words {
        let read = match word.read {
            Some(read) => hiragana(read),
            None if word.written.chars().all(is_kana) => hiragana(word.written),
            None if !word.written.chars().any(is_kanji) => continue,
            None => return Vec::new(),
        };
        plain.push_str(&read);
        let compound = before.is_some_and(|before| before.chars().last().is_some_and(is_kanji))
            && word.written.chars().next().is_some_and(is_kanji);
        let mut kana = read.chars();
        match (compound, kana.next().and_then(voice)) {
            (true, Some(first)) => {
                voiced.push(first);
                voiced.extend(kana);
            }
            _ => voiced.push_str(&read),
        }
        before = Some(word.written);
    }
    if plain.is_empty() {
        return Vec::new();
    }
    if voiced == plain {
        vec![plain]
    } else {
        vec![plain, voiced]
    }
}

/// The voiced form of the kana `c`, if it has one.
fn voice(c: char) -> Option<char> {
    let voiced = match c {
        'か' => 'が',
        'き' => 'ぎ',
        'く' => 'ぐ',
        'け' => 'げ',
        'こ' => 'ご',
        'さ' => 'ざ',
        'し' => 'じ',
        'す' => 'ず',
        'せ' => 'ぜ',
        'そ' => 'ぞ',
        'た' => 'だ',
        'ち' => 'ぢ',
        'つ' => 'づ',
        'て' => 'で',
        'と' => 'ど',
        'は' => 'ば',
        'ひ' => 'び',
        'ふ' => 'ぶ',
        'へ' => 'べ',
        'ほ' => 'ぼ',
        _ => return None,
    };
    Some(voiced)
}

/// The analyser, with a dictionary in the form Lindera builds.
pub struct Reader {
    segmenter: Segmenter,
}

impl Reader {
    /// The analyser with the dictionary in the folder `dictionary`.
    ///
    /// # Errors
    ///
    /// When the folder holds no dictionary Lindera can load.
    pub fn open(dictionary: &Path) -> Result<Self, String> {
        let path = dictionary
            .to_str()
            .ok_or_else(|| format!("{}: not a UTF-8 path", dictionary.display()))?;
        let dictionary =
            load_dictionary(path).map_err(|error| format!("{}: {error}", dictionary.display()))?;
        Ok(Self {
            segmenter: Segmenter::new(Mode::Normal, dictionary, None),
        })
    }

    /// The readings of `name`, as [`compose`] has them.
    #[must_use]
    pub fn read(&self, name: &str) -> Vec<String> {
        let Ok(mut tokens) = self.segmenter.segment(Cow::Borrowed(name)) else {
            return Vec::new();
        };
        let found: Vec<(String, Option<String>)> = tokens
            .iter_mut()
            .map(|token| {
                let written = token.surface.as_ref().to_owned();
                // the reading is the eighth of the details of IPADIC ("*" when unknown)
                let read = token
                    .details()
                    .get(READING)
                    .filter(|read| **read != "*" && !read.is_empty())
                    .map(|read| (*read).to_owned());
                (written, read)
            })
            .collect();
        let words: Vec<Word> = found
            .iter()
            .map(|(written, read)| Word {
                written,
                read: read.as_deref(),
            })
            .collect();
        compose(&words)
    }
}

/// Where the reading is among the details of a word of IPADIC.
const READING: usize = 7;

#[cfg(test)]
mod tests {
    use super::*;

    fn word<'a>(written: &'a str, read: Option<&'a str>) -> Word<'a> {
        Word { written, read }
    }

    #[test]
    fn a_known_word_reads_as_the_dictionary_says_in_hiragana() {
        assert_eq!(compose(&[word("笑顔", Some("エガオ"))]), ["えがお"]);
        assert_eq!(compose(&[word("スカート", Some("スカート"))]), ["すかーと"]);
    }

    #[test]
    fn a_word_in_kana_reads_as_it_is_written() {
        assert_eq!(compose(&[word("ニーソックス", None)]), ["にーそっくす"]);
        assert_eq!(
            compose(&[word("黒い", Some("クロイ")), word("ニーソックス", None)]),
            ["くろいにーそっくす"]
        );
    }

    #[test]
    fn what_is_neither_kana_nor_kanji_is_left_out() {
        assert_eq!(
            compose(&[word("T", None), word("シャツ", Some("シャツ"))]),
            ["しゃつ"]
        );
    }

    #[test]
    fn a_name_with_a_kanji_word_the_dictionary_does_not_know_has_no_reading() {
        assert!(compose(&[word("赤", Some("アカ")), word("髪", None)]).is_empty());
        assert!(compose(&[]).is_empty());
        assert!(compose(&[word("T", None)]).is_empty(), "nothing to read");
    }

    #[test]
    fn a_kanji_word_after_another_may_be_voiced() {
        assert_eq!(
            compose(&[word("赤", Some("アカ")), word("髪", Some("カミ"))]),
            ["あかかみ", "あかがみ"]
        );
        assert_eq!(
            compose(&[word("青", Some("アオ")), word("空", Some("ソラ"))]),
            ["あおそら", "あおぞら"]
        );
        assert_eq!(
            compose(&[
                word("本", Some("ホン")),
                word("棚", Some("タナ")),
                word("箱", Some("ハコ"))
            ]),
            ["ほんたなはこ", "ほんだなばこ"],
            "each one after the first"
        );
    }

    #[test]
    fn only_a_kanji_word_after_a_kanji_word_is_voiced() {
        assert_eq!(
            compose(&[word("黒い", Some("クロイ")), word("服", Some("フク"))]),
            ["くろいふく"],
            "after a word ending in kana"
        );
        assert_eq!(
            compose(&[
                word("長袖", Some("ナガソデ")),
                word("の", Some("ノ")),
                word("シャツ", Some("シャツ"))
            ]),
            ["ながそでのしゃつ"]
        );
        assert_eq!(
            compose(&[word("主観", Some("シュカン")), word("視点", Some("シテン"))]),
            ["しゅかんしてん", "しゅかんじてん"]
        );
        assert_eq!(
            compose(&[word("赤", Some("アカ")), word("目", Some("メ"))]),
            ["あかめ"],
            "め has no voiced form"
        );
    }
}
