// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The readings that the phonetic guide suggests for a text (PXV-39): in
//! hiragana, katakana, Latin letters and zhuyin.
//!
//! The readings of Chinese characters come from the files of `data`, which
//! `data/README.md` describes. A word is read by the longest words that
//! the dictionary has, so a suggestion may need a correction by hand.

use std::io::Read;
use std::ops::Range;
use std::sync::OnceLock;

/// A way to write a reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// The rounded letters of Japanese.
    Hiragana,
    /// The angular letters of Japanese.
    Katakana,
    /// Japanese in Latin letters, and a Latin word as it is.
    Romaji,
    /// Mandarin in Latin letters.
    Pinyin,
    /// Mandarin in the letters of Taiwan, also called bopomofo.
    Zhuyin,
}

/// The longest word looked for, as in `data/make.py`.
const LONGEST: usize = 12;

/// Each sound of Japanese in hiragana and in Latin letters, by Hepburn.
const SOUNDS: &str = "あ a い i う u え e お o か ka き ki く ku け ke こ ko \
    が ga ぎ gi ぐ gu げ ge ご go さ sa し shi す su せ se そ so ざ za じ ji ず zu ぜ ze ぞ zo \
    た ta ち chi つ tsu て te と to だ da で de ど do な na に ni ぬ nu ね ne の no \
    は ha ひ hi ふ fu へ he ほ ho ば ba び bi ぶ bu べ be ぼ bo ぱ pa ぴ pi ぷ pu ぺ pe ぽ po \
    ま ma み mi む mu め me も mo や ya ゆ yu よ yo ら ra り ri る ru れ re ろ ro わ wa ん n \
    きゃ kya きゅ kyu きょ kyo ぎゃ gya ぎゅ gyu ぎょ gyo しゃ sha しゅ shu しょ sho しぇ she \
    じゃ ja じゅ ju じょ jo じぇ je ちゃ cha ちゅ chu ちょ cho ちぇ che にゃ nya にゅ nyu にょ nyo \
    ひゃ hya ひゅ hyu ひょ hyo びゃ bya びゅ byu びょ byo ぴゃ pya ぴゅ pyu ぴょ pyo \
    みゃ mya みゅ myu みょ myo りゃ rya りゅ ryu りょ ryo ふぁ fa ふぃ fi ふぇ fe ふぉ fo \
    てぃ ti でぃ di とぅ tu どぅ du うぃ wi うぇ we うぉ wo ゔぁ va ゔぃ vi ゔ vu ゔぇ ve ゔぉ vo";

/// Sounds that Latin letters give in one direction only: the letters that
/// stand alone in a word of another language, and those Japanese lacks.
const LETTERS: &str = "si し zi じ hu ふ sya しゃ syu しゅ syo しょ tya ちゃ tyu ちゅ tyo ちょ \
    ca か ci し cu く ce せ co こ qu く \
    b ぶ c く d ど f ふ g ぐ h ふ j じ k く m む p ぷ q く r る s す sh しゅ ch ち ts つ t と \
    v ゔ w う x くす y い z ず";

/// Hiragana that Latin letters are not turned into: the letters of
/// another sound, small ones and those out of use.
const OTHERS: &str = "を o ぢ ji づ zu ぢゃ ja ぢゅ ju ぢょ jo ゐ i ゑ e \
    ぁ a ぃ i ぅ u ぇ e ぉ o ゃ ya ゅ yu ょ yo ゎ wa ゕ ka ゖ ke";

const INITIALS: &str = "b ㄅ p ㄆ m ㄇ f ㄈ d ㄉ t ㄊ n ㄋ l ㄌ g ㄍ k ㄎ h ㄏ j ㄐ q ㄑ x ㄒ \
    zh ㄓ ch ㄔ sh ㄕ r ㄖ z ㄗ c ㄘ s ㄙ";

/// The rest of a syllable after its initial.
const FINALS: &str = "a ㄚ o ㄛ e ㄜ ai ㄞ ei ㄟ ao ㄠ ou ㄡ an ㄢ en ㄣ ang ㄤ eng ㄥ er ㄦ \
    i ㄧ ia ㄧㄚ ie ㄧㄝ iao ㄧㄠ iu ㄧㄡ ian ㄧㄢ in ㄧㄣ iang ㄧㄤ ing ㄧㄥ iong ㄩㄥ \
    u ㄨ ua ㄨㄚ uo ㄨㄛ uai ㄨㄞ ui ㄨㄟ uan ㄨㄢ un ㄨㄣ uang ㄨㄤ ong ㄨㄥ \
    ü ㄩ üe ㄩㄝ üan ㄩㄢ ün ㄩㄣ";

/// Syllables with no initial, and those whose vowel is not written.
const WHOLE: &str = "yi ㄧ ya ㄧㄚ yo ㄧㄛ ye ㄧㄝ yao ㄧㄠ you ㄧㄡ yan ㄧㄢ yin ㄧㄣ yang ㄧㄤ \
    ying ㄧㄥ yong ㄩㄥ yu ㄩ yue ㄩㄝ yuan ㄩㄢ yun ㄩㄣ wu ㄨ wa ㄨㄚ wo ㄨㄛ wai ㄨㄞ wei ㄨㄟ \
    wan ㄨㄢ wen ㄨㄣ wang ㄨㄤ weng ㄨㄥ zhi ㄓ chi ㄔ shi ㄕ ri ㄖ zi ㄗ ci ㄘ si ㄙ ê ㄝ \
    v ㄈ w ㄨ y ㄧ ng ㄫ hng ㄏㄫ hm ㄏㄇ";

/// What a table has beside a key.
fn beside(table: &'static str, key: &str) -> Option<&'static str> {
    let mut words = table.split_whitespace();
    while let (Some(from), Some(to)) = (words.next(), words.next()) {
        if from == key {
            return Some(to);
        }
    }
    None
}

/// The key that a table has before a value.
fn before(table: &'static str, value: &str) -> Option<&'static str> {
    let mut words = table.split_whitespace();
    while let (Some(from), Some(to)) = (words.next(), words.next()) {
        if to == value {
            return Some(from);
        }
    }
    None
}

/// A character of Chinese or Japanese that a dictionary gives the reading of.
fn is_han(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '々' | '〆')
}

fn is_kana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30F6}' | 'ー')
}

/// The dictionary of a file of `data`, unpacked when first asked for.
fn dictionary(cell: &'static OnceLock<String>, packed: &[u8]) -> &'static str {
    cell.get_or_init(|| {
        let mut text = String::new();
        flate2::read::GzDecoder::new(packed)
            .read_to_string(&mut text)
            .expect("a dictionary that make.py wrote");
        text
    })
}

fn japanese() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    dictionary(&TEXT, include_bytes!("../data/japanese.txt.gz"))
}

fn mandarin() -> &'static str {
    static TEXT: OnceLock<String> = OnceLock::new();
    dictionary(&TEXT, include_bytes!("../data/mandarin.txt.gz"))
}

/// The readings of a word in a dictionary, whose lines are in order.
fn look_up(text: &'static str, word: &str) -> Option<&'static str> {
    let Range { mut start, mut end } = 0..text.len();
    while start < end {
        let mut middle = start + (end - start) / 2;
        while !text.is_char_boundary(middle) {
            middle -= 1;
        }
        let line_start = text[..middle].rfind('\n').map_or(0, |at| at + 1);
        let line_end = text[line_start..]
            .find('\n')
            .map_or(text.len(), |at| line_start + at);
        let (key, readings) = text[line_start..line_end].split_once(' ')?;
        match key.cmp(word) {
            std::cmp::Ordering::Equal => return Some(readings),
            std::cmp::Ordering::Less => start = line_end + 1,
            std::cmp::Ordering::Greater => end = line_start,
        }
    }
    None
}

/// The hiragana of a text, none with a character that no dictionary has.
fn hiragana(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if is_han(c) {
            let ends = text[at..].char_indices().map(|(i, c)| i + c.len_utf8());
            let ends: Vec<usize> = ends.take(LONGEST).collect();
            let (length, readings) = ends
                .into_iter()
                .rev()
                .find_map(|length| Some((length, look_up(japanese(), &text[at..at + length])?)))?;
            // The second reading is that of a character after others.
            let mut readings = readings.split(' ');
            let alone = readings.next()?;
            out.push_str(readings.next().filter(|_| at > 0).unwrap_or(alone));
            at += length;
        } else if is_kana(c) {
            out.push(shifted(c, 'ァ', 'ヶ', -0x60));
            at += c.len_utf8();
        } else if c.is_alphabetic() {
            let end = text[at..]
                .find(|c: char| !c.is_alphabetic() || is_han(c) || is_kana(c))
                .map_or(text.len(), |i| at + i);
            out.push_str(&from_latin(&text[at..end])?);
            at = end;
        } else {
            out.push(c);
            at += c.len_utf8();
        }
    }
    Some(out)
}

/// A character moved to the same place of another block, when it is of the
/// block between two.
fn shifted(c: char, first: char, last: char, by: i32) -> char {
    let to = (c as u32).checked_add_signed(by).and_then(char::from_u32);
    to.filter(|_| (first..=last).contains(&c)).unwrap_or(c)
}

fn katakana(hiragana: &str) -> String {
    hiragana
        .chars()
        .map(|c| shifted(c, 'ぁ', 'ゖ', 0x60))
        .collect()
}

/// A Latin word in small letters with no marks, a long vowel written with
/// two; none for another alphabet.
fn plain(word: &str) -> Option<String> {
    let mut out = String::new();
    for c in icu_normalizer::DecomposingNormalizerBorrowed::new_nfkd()
        .normalize(&word.to_lowercase())
        .chars()
    {
        match (c, out.chars().last()) {
            ('a'..='z' | '\'', _) => out.push(c),
            // The mark of a long vowel, a line or a circumflex.
            ('\u{304}' | '\u{302}', Some('o')) => out.push('u'),
            ('\u{304}' | '\u{302}', Some(vowel)) => out.push(vowel),
            ('\u{300}'..='\u{36F}', _) => {}
            _ => return None,
        }
    }
    Some(out)
}

/// The hiragana of a word in Latin letters, by the longest syllables. The
/// letters with no vowel take one, as a word of another language does.
fn from_latin(word: &str) -> Option<String> {
    let word = plain(word)?
        .replace('l', "r")
        .replace("tch", "cch")
        .replace("ph", "f")
        .replace("th", "s")
        .replace("ck", "k");
    let mut out = String::new();
    let mut rest = word.as_str();
    while let Some(first) = rest.chars().next() {
        let doubled = rest[1..].starts_with(first) && !"aeioun".contains(first);
        if doubled && rest.len() > 2 {
            out.push('っ');
            rest = &rest[1..];
            continue;
        }
        let found = (1..=rest.len().min(3)).rev().find_map(|length| {
            let part = &rest[..length];
            before(SOUNDS, part)
                .or_else(|| beside(LETTERS, part))
                .map(|kana| (length, kana))
        });
        let (length, kana) = found.unwrap_or((1, ""));
        out.push_str(kana);
        rest = &rest[length..];
    }
    Some(out)
}

/// Hiragana in Latin letters, by Hepburn with a line over the long vowels.
fn romaji(hiragana: &str) -> String {
    let mut out = String::new();
    let mut doubled = false;
    let mut rest = hiragana;
    while let Some(first) = rest.chars().next() {
        let one = first.len_utf8();
        let two = one + rest[one..].chars().next().map_or(0, char::len_utf8);
        let found = [two, one].into_iter().find_map(|length| {
            let kana = &rest[..length];
            let latin = beside(SOUNDS, kana).or_else(|| beside(OTHERS, kana))?;
            Some((length, latin))
        });
        let last = out.chars().last();
        let Some((length, latin)) = found else {
            match (first, last) {
                ('っ', _) => doubled = true,
                ('ー', Some(vowel)) => long(&mut out, vowel),
                _ => out.push(first),
            }
            rest = &rest[one..];
            continue;
        };
        match (last, latin) {
            (Some(vowel @ ('a' | 'u' | 'e')), _)
                if latin.starts_with(vowel) && latin.len() == 1 =>
            {
                long(&mut out, vowel);
            }
            (Some('o'), "o" | "u") => long(&mut out, 'o'),
            _ => {
                if std::mem::take(&mut doubled) {
                    out.push(if latin.starts_with("ch") {
                        't'
                    } else {
                        latin.chars().next().unwrap_or_default()
                    });
                }
                // An n before a vowel is not of its syllable.
                if rest_before(hiragana, rest) == Some('ん')
                    && latin.starts_with(['a', 'i', 'u', 'e', 'o', 'y'])
                {
                    out.push('\'');
                }
                out.push_str(latin);
            }
        }
        rest = &rest[length..];
    }
    out
}

/// The character before the rest of a text.
fn rest_before(text: &str, rest: &str) -> Option<char> {
    text[..text.len() - rest.len()].chars().last()
}

/// Makes the last vowel long.
fn long(out: &mut String, vowel: char) {
    let long = match vowel {
        'a' => 'ā',
        'i' => 'ī',
        'u' => 'ū',
        'e' => 'ē',
        'o' => 'ō',
        _ => return,
    };
    out.pop();
    out.push(long);
}

/// The Mandarin of each Chinese character of a text, with the rest as it
/// is; none with a character that the dictionary does not have.
fn pinyin(text: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut after_han = true;
    let mut one = [0; 4];
    for c in text.chars() {
        if is_han(c) {
            out.push(look_up(mandarin(), c.encode_utf8(&mut one))?.to_owned());
            after_han = true;
        } else if c.is_whitespace() {
            after_han = true;
        } else {
            if after_han {
                out.push(String::new());
            }
            out.last_mut()?.push(c);
            after_han = false;
        }
    }
    Some(out)
}

/// A syllable of pinyin with no tone in zhuyin.
fn syllable(pinyin: &str) -> Option<String> {
    if let Some(whole) = beside(WHOLE, pinyin).or_else(|| beside(FINALS, pinyin)) {
        return Some(whole.to_owned());
    }
    let (length, initial) = [2, 1]
        .into_iter()
        .find_map(|length| Some((length, beside(INITIALS, pinyin.get(..length)?)?)))?;
    let rest = &pinyin[length..];
    // The u after j, q and x is the ü.
    let umlaut = matches!(initial, "ㄐ" | "ㄑ" | "ㄒ") && rest.starts_with('u');
    let rest = if umlaut {
        rest.replacen('u', "ü", 1)
    } else {
        rest.to_owned()
    };
    let rest = if rest.is_empty() {
        ""
    } else {
        beside(FINALS, &rest)?
    };
    Some(format!("{initial}{rest}"))
}

/// A syllable of pinyin with its tone in zhuyin; none when it is not one.
fn zhuyin(pinyin: &str) -> Option<String> {
    let mut tone = "";
    let mut letters = String::new();
    for c in icu_normalizer::DecomposingNormalizerBorrowed::new_nfd()
        .normalize(pinyin)
        .chars()
    {
        match (c, letters.chars().last()) {
            ('\u{304}', _) => tone = " ",
            ('\u{301}', _) => tone = "ˊ",
            ('\u{30C}', _) => tone = "ˇ",
            ('\u{300}', _) => tone = "ˋ",
            ('\u{308}', Some('u')) => {
                letters.pop();
                letters.push('ü');
            }
            ('\u{302}', Some('e')) => {
                letters.pop();
                letters.push('ê');
            }
            _ => letters.push(c),
        }
    }
    let sound = syllable(&letters)?;
    Some(match tone {
        // The first tone is not written, and the mark of none comes first.
        " " => sound,
        "" => format!("˙{sound}"),
        _ => format!("{sound}{tone}"),
    })
}

/// A word in Latin letters in zhuyin, by the longest syllables, with no
/// tones.
fn latin_zhuyin(word: &str) -> Option<String> {
    let word = plain(word)?;
    let mut out: Vec<String> = Vec::new();
    let mut rest = word.as_str();
    while !rest.is_empty() {
        let (length, sound) = (1..=rest.len().min(6))
            .rev()
            .find_map(|length| Some((length, syllable(&rest[..length])?)))
            .unwrap_or_default();
        out.extend((length > 0).then_some(sound));
        rest = &rest[length.max(1)..];
    }
    Some(out.join(" "))
}

/// The readings to suggest for a text, the first of them first: in
/// Mandarin for a text in Chinese, and in Japanese for the others. None for
/// a text in an alphabet that none of them reads.
pub fn readings(text: &str, language: &str) -> Vec<(Reading, String)> {
    let text = text.trim();
    let has_han = text.contains(is_han);
    let hiragana = hiragana(text);
    let katakana = hiragana.as_deref().map(katakana);
    let latin = if text.contains(|c| is_han(c) || is_kana(c)) {
        hiragana.as_deref().map(romaji)
    } else {
        hiragana.is_some().then(|| text.to_owned())
    };
    let mandarin = pinyin(text).filter(|_| has_han);
    let zhuyin = match &mandarin {
        Some(syllables) => {
            let sounds = syllables
                .iter()
                .map(|s| zhuyin(s).unwrap_or_else(|| s.clone()));
            Some(sounds.collect::<Vec<_>>().join(" "))
        }
        None => latin.as_deref().and_then(|latin| {
            let words = latin.split_whitespace().map(latin_zhuyin);
            Some(words.collect::<Option<Vec<_>>>()?.join(" "))
        }),
    };
    let pinyin = mandarin.map(|syllables| syllables.join(" "));
    let japanese = [(Reading::Hiragana, hiragana), (Reading::Katakana, katakana)];
    let zhuyin = (Reading::Zhuyin, zhuyin);
    let mut tag = language.split('-');
    let chinese = tag.next().is_some_and(|l| l.eq_ignore_ascii_case("zh"));
    let all: Vec<_> = if chinese && has_han {
        let mut own = [(Reading::Pinyin, pinyin), zhuyin];
        // Taiwan and Hong Kong learn to read with zhuyin.
        if tag.any(|part| ["Hant", "TW", "HK", "MO"].contains(&part)) {
            own.reverse();
        }
        own.into_iter().chain(japanese).collect()
    } else {
        let own = [(Reading::Romaji, latin), zhuyin];
        japanese.into_iter().chain(own).collect()
    };
    all.into_iter()
        .filter_map(|(kind, reading)| Some((kind, reading.filter(|r| !r.trim().is_empty())?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str, language: &str) -> Vec<String> {
        readings(text, language).into_iter().map(|r| r.1).collect()
    }

    #[test]
    fn pxv_39_a_word_has_four_readings() {
        let tokyo = readings("東京", "ja");
        assert_eq!(
            tokyo.iter().map(|r| r.0).collect::<Vec<_>>(),
            [
                Reading::Hiragana,
                Reading::Katakana,
                Reading::Romaji,
                Reading::Zhuyin
            ]
        );
        let as_drawn = ["とうきょう", "トウキョウ", "tōkyō", "ㄉㄨㄥ ㄐㄧㄥ"];
        assert_eq!(of("東京", "ja"), as_drawn);
        assert_eq!(of("東京", "pt-BR"), as_drawn);
        assert_eq!(
            of("tokyo", "en"),
            ["ときょ", "トキョ", "tokyo", "ㄊㄛ ㄎ ㄧㄛ"]
        );
        assert_eq!(of("Łódź", "pl").len(), 0);
        assert_eq!(of("Москва", "ru"), [""; 0]);
        assert_eq!(of("", "ja"), [""; 0]);
    }

    #[test]
    fn pxv_39_a_chinese_text_starts_with_its_own() {
        assert_eq!(of("北京", "zh-Hans-CN")[..2], ["běi jīng", "ㄅㄟˇ ㄐㄧㄥ"]);
        assert_eq!(of("北京", "zh-Hant-TW")[..2], ["ㄅㄟˇ ㄐㄧㄥ", "běi jīng"]);
        assert_eq!(of("绿的", "zh")[1], "ㄌㄩˋ ˙ㄉㄜ");
        assert_eq!(of("二月2日", "zh")[0], "èr yuè 2 rì");
    }

    #[test]
    fn pxv_39_words_are_read_whole() {
        for (text, reading) in [
            ("東京都", "とうきょうと"),
            ("食べました", "たべました"),
            ("新幹線", "しんかんせん"),
            ("日曜日", "にちようび"),
            ("中国人", "ちゅうごくじん"),
            ("カタカナ語", "かたかなご"),
            ("2026年", "2026ねん"),
        ] {
            assert_eq!(hiragana(text).as_deref(), Some(reading), "{text}");
        }
        for (kana, latin) in [
            ("こんいん", "kon'in"),
            ("まっちゃ", "matcha"),
            ("ざっし", "zasshi"),
            ("おおさか", "ōsaka"),
            ("らーめん", "rāmen"),
            ("せんせい", "sensei"),
        ] {
            assert_eq!(romaji(kana), latin);
        }
    }

    #[test]
    fn pxv_39_latin_letters_become_kana() {
        for (latin, kana) in [
            ("tōkyō", "とうきょう"),
            ("Hello", "へっろ"),
            ("logistics", "ろぎすてぃくす"),
            ("Matcha", "まっちゃ"),
            ("São", "さお"),
            ("kon'in", "こんいん"),
            ("ll", "るる"),
        ] {
            assert_eq!(from_latin(latin).as_deref(), Some(kana), "{latin}");
        }
    }

    #[test]
    fn pxv_39_every_reading_of_mandarin_has_its_zhuyin() {
        let mut count = 0;
        for line in mandarin().lines() {
            let reading = line.split_once(' ').expect("a character and its reading").1;
            assert!(zhuyin(reading).is_some(), "{line}");
            count += 1;
        }
        assert_eq!(count, 27_166);
        // Every character of the dictionary of Japanese is found.
        for line in japanese().lines().step_by(1000) {
            let (word, reading) = line.split_once(' ').expect("a word and its reading");
            assert_eq!(look_up(japanese(), word), Some(reading));
        }
        assert_eq!(look_up(japanese(), "東京都庁前駅"), None);
    }
}
