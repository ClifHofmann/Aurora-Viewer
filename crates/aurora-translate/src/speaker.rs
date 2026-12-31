//! The language a person writes in, from several of their lines: whatlang
//! guesses on the few words of one chat line (`lang::SKIP_CONFIDENCE`), and
//! is far surer of the same person's last lines read together. Where they
//! stay unclear, a TranslateGemma model is asked ([`Speaker::question`]);
//! with any other model they are read again with the next lines.

use crate::lang::{self, Language};
use crate::words::{self, Said};
use std::collections::VecDeque;

/// The lines read together.
const LINES: usize = 8;
/// The characters kept of a line: one long paste must not outweigh the rest.
const LINE_CHARS: usize = 160;
/// The confidence, among our languages, from which the lines read together
/// say the language (`examples/speakers.rs` measures it).
pub const LEARN_CONFIDENCE: f64 = 0.8;
/// The letters needed before anything is said, but for a script that names
/// its language.
const MIN_LETTERS: usize = 12;
/// A known language changes when the last lines, this many, are read as
/// another one, and most of them alone lean to it: a greeting in English
/// changes nothing.
const SWITCH_LINES: usize = 3;

/// The lines heard before the model is asked, and before it is asked again
/// after an answer that said nothing.
const ASK_LINES: u32 = 3;
/// The lines heard before the model is asked again after it named a language
/// outside our list, or the one known already.
const ASK_AGAIN_LINES: u32 = 8;

/// The language a model named for lines (`Engine::name_language`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Ours(Language),
    /// A language outside our list.
    Other,
    /// No language, or several.
    Unclear,
}

impl Named {
    /// Reads the model's answer.
    pub fn read(answer: &str) -> Self {
        let answer = answer.to_lowercase();
        let mut ours = Language::ALL
            .into_iter()
            .filter(|l| answer.contains(&l.english_name().to_lowercase()));
        match (ours.next(), ours.next()) {
            (Some(language), None) => Named::Ours(language),
            (Some(_), Some(_)) => Named::Unclear,
            (None, _) => {
                let word = answer.trim_matches(|c: char| !c.is_alphabetic());
                if !word.is_empty() && word.chars().all(char::is_alphabetic) {
                    Named::Other
                } else {
                    Named::Unclear
                }
            }
        }
    }
}

/// What was heard of one person.
#[derive(Clone, Debug, Default)]
pub struct Speaker {
    lines: VecDeque<String>,
    known: Option<Language>,
    /// The lines heard in all, and how many before the model may be asked.
    heard: u32,
    ask_at: u32,
    /// The model was asked, and nothing was learned since.
    asked: bool,
}

impl Speaker {
    /// A person whose language is known already (an earlier session's).
    pub fn knowing(language: Language) -> Self {
        Speaker {
            known: Some(language),
            ..Speaker::default()
        }
    }

    pub fn language(&self) -> Option<Language> {
        self.known
    }

    /// Hears a line; the language when it becomes known or changes. A line
    /// said again tells nothing new.
    pub fn hear(&mut self, text: &str) -> Option<Language> {
        if !lang::has_translatable_text(text) {
            return None;
        }
        let line: String = lang::detection_text(text).chars().take(LINE_CHARS).collect();
        if self.lines.contains(&line) {
            return None;
        }
        self.lines.push_back(line);
        self.heard = self.heard.saturating_add(1);
        while self.lines.len() > LINES {
            self.lines.pop_front();
        }
        let heard = match self.known {
            None => read_together(self.lines.iter()),
            Some(known) => {
                self.lines.len().checked_sub(SWITCH_LINES)?;
                read_together(self.recent()).filter(|&new| {
                    let leaning = self.recent().filter(|line| lang::leans_to(line, new) && !leans(line, known));
                    new != known && leaning.count() * 2 > SWITCH_LINES
                })
            }
        }?;
        self.learn(heard);
        Some(heard)
    }

    /// The last lines, to put to the model when they leave the language
    /// unclear: none known yet, or none of them leans to the known one. Asked
    /// once, until [`Speaker::answered`] and some more lines.
    pub fn question(&mut self) -> Option<String> {
        if self.asked || self.heard < self.ask_at.max(ASK_LINES) || self.lines.len() < SWITCH_LINES {
            return None;
        }
        let lines: Vec<&str> = match self.known {
            None => self.lines.iter().map(String::as_str).collect(),
            Some(known) if self.recent().any(|line| leans(line, known)) => return None,
            Some(_) => self.recent().map(String::as_str).collect(),
        };
        let text = lines.join("\n");
        if letters(&text) < MIN_LETTERS {
            return None;
        }
        self.asked = true;
        Some(text)
    }

    /// The model's answer to [`Speaker::question`] (`Unclear` when none
    /// came); the language when it becomes known or changes. Nothing when the
    /// lines heard meanwhile said it.
    pub fn answered(&mut self, named: Named) -> Option<Language> {
        if !std::mem::take(&mut self.asked) {
            return None;
        }
        let wait = if named == Named::Unclear { ASK_LINES } else { ASK_AGAIN_LINES };
        self.ask_at = self.heard.saturating_add(wait);
        match named {
            Named::Ours(language) if self.known != Some(language) => {
                self.learn(language);
                Some(language)
            }
            _ => None,
        }
    }

    /// The last [`SWITCH_LINES`] lines.
    fn recent(&self) -> impl Iterator<Item = &String> {
        self.lines.iter().skip(self.lines.len().saturating_sub(SWITCH_LINES))
    }

    fn learn(&mut self, language: Language) {
        self.known = Some(language);
        self.asked = false;
        // the lines of the language left behind no longer count
        while self.lines.len() > SWITCH_LINES {
            self.lines.pop_front();
        }
    }
}

/// The confidence from which whatlang's guess of another language counts
/// against a line without everyday words (`examples/speakers.rs`).
const FOREIGN_CONFIDENCE: f64 = 0.3;

/// Whether a line too short to say its language surely
/// (`lang::SKIP_CONFIDENCE`) is in `known`, the language its writer is known
/// to use. Its everyday words decide; without any it is, unless whatlang
/// names another language with some confidence: loan words and names
/// ("speedlights kicken") pass for English on their letters alone.
pub fn in_known_language(text: &str, known: Language) -> bool {
    let text = lang::detection_text(text);
    // (another script)
    if lang::detect_among(&text, &[known]).is_none() {
        return false;
    }
    let (own, other) = words::against(&text, known);
    if own != other {
        // (some words of its own keep a line whose letters lean to it)
        return own > other || (own > 0.0 && lang::leans_to(&text, known));
    }
    lang::leans_to(&text, known)
        || (own == 0.0 && lang::detect_among(&text, &Language::ALL).is_none_or(|d| d.confidence < FOREIGN_CONFIDENCE))
}

/// Whether a line of a person known to use `known` leans to it
/// (`lang::leans_to`, or Japanese in Han characters alone).
fn leans(line: &str, known: Language) -> bool {
    lang::leans_to(line, known) || lang::in_kanji(line, Some(known))
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| c.is_alphabetic()).count()
}

/// The language of lines read together, when they say it surely: by their
/// everyday words, else by whatlang unless the words name a language outside
/// our list. Never Danish by whatlang alone: Norwegian and Swedish pass for
/// it with the same confidence (measured). Nor Chinese from lines that may
/// all be Japanese (`lang::maybe_kanji`).
fn read_together<'a>(lines: impl Iterator<Item = &'a String>) -> Option<Language> {
    let lines: Vec<&str> = lines.map(String::as_str).collect();
    let text = lines.join("\n");
    match words::said(&text) {
        Said::Ours(language) => return Some(language),
        Said::Other => return None,
        Said::Unsure => {}
    }
    if lang::detect(&text).is_some_and(|d| d.language.is_none()) {
        return None;
    }
    let d = lang::detect_among(&text, &Language::ALL)?;
    let language = d.language.filter(|&l| l != Language::Danish)?;
    if language == Language::Chinese && lines.iter().all(|line| lang::maybe_kanji(line)) {
        return None;
    }
    // (Finnish passes for German with a high confidence, without one of its
    // words)
    let written_so = language.wide_script() || (letters(&text) >= MIN_LETTERS && words::any_of(&text, language));
    (d.confidence >= LEARN_CONFIDENCE && written_so).then_some(language)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hear(speaker: &mut Speaker, lines: &[&str]) -> Vec<Language> {
        lines.iter().filter_map(|line| speaker.hear(line)).collect()
    }

    #[test]
    fn a_japanese_writers_kanji_do_not_make_them_chinese() {
        let kanji = ["了解", "大丈夫", "最高", "今夜無理", "残念"];
        let mut known = Speaker::knowing(Language::Japanese);
        assert_eq!(hear(&mut known, &kanji), []);
        assert_eq!(known.question(), None);
        // unknown yet: no language, then their first line with kana says it
        let mut new = Speaker::default();
        assert_eq!(hear(&mut new, &["了解", "今から行くね"]), [Language::Japanese]);
        // Chinese lines are still learned, and still change a language
        assert_eq!(hear(&mut Speaker::default(), &["你好"]), [Language::Chinese]);
        let chinese = ["你好", "你在哪里？", "我们去跳舞吧"];
        assert_eq!(hear(&mut known, &chinese), [Language::Chinese]);
    }

    const GERMAN: [&str; 4] = [
        "okay werde mir die mal anschauen",
        "jo bin gleich wieder da",
        "kannst du mir mal nen tp schicken",
        "wer kommt mit zur party?",
    ];

    #[test]
    fn a_language_is_learned_from_a_few_casual_lines() {
        let mut speaker = Speaker::default();
        assert_eq!(hear(&mut speaker, &GERMAN), [Language::German]);
        assert_eq!(speaker.language(), Some(Language::German));
        // a script that names its language: at once
        assert_eq!(Speaker::default().hear("こんばんは"), Some(Language::Japanese));
        // nothing to read
        assert_eq!(hear(&mut Speaker::default(), &["lol", ":)", "123", "😀"]), []);
    }

    #[test]
    fn one_foreign_line_changes_nothing_a_switch_does() {
        let mut speaker = Speaker::knowing(Language::German);
        assert_eq!(
            hear(
                &mut speaker,
                &[GERMAN[0], "thanks everyone, see you all tomorrow", GERMAN[1], GERMAN[2]]
            ),
            []
        );
        assert_eq!(speaker.language(), Some(Language::German));
        let french = [
            "bonsoir, je suis désolée pour hier soir",
            "je reviens dans cinq minutes, attendez moi",
            "elle est vraiment trop belle ta maison",
        ];
        assert_eq!(hear(&mut speaker, &french), [Language::French]);
    }

    #[test]
    fn a_language_outside_the_list_never_passes_for_a_neighbour() {
        let finnish = ["moi", "miten päivä meni", "pitää herätä aikaisin", "näyttää tosi hyvältä"];
        assert_eq!(hear(&mut Speaker::default(), &finnish), []);
        let mut speaker = Speaker::default();
        let lines = ["kan du sende meg en tp", "er straks tilbake", "hvor har du kjøpt den kjolen"];
        assert_eq!(hear(&mut speaker, &lines), []);
        let question = speaker.question().expect("unclear lines are put to the model");
        assert_eq!(question, lines.join("\n"));
        assert_eq!(speaker.question(), None, "asked once");
        assert_eq!(speaker.answered(Named::Other), None);
        // not asked again before some more lines
        assert_eq!(hear(&mut speaker, &["god natt alle sammen"]), []);
        assert_eq!(speaker.question(), None);
        assert_eq!(speaker.language(), None);
    }

    #[test]
    fn close_languages_are_told_apart_without_a_model() {
        let spanish = ["hola guapa", "me mandas un tp porfa", "ahora vuelvo", "donde compraste ese vestido"];
        assert_eq!(hear(&mut Speaker::default(), &spanish), [Language::Spanish]);
        let danish = ["kan du sende mig en tp", "er straks tilbage", "hvor har du købt den kjole"];
        assert_eq!(hear(&mut Speaker::default(), &danish), [Language::Danish]);
    }

    #[test]
    fn a_model_that_can_says_what_the_lines_leave_unclear() {
        let mut speaker = Speaker::default();
        // (a laugh is no line)
        hear(&mut speaker, &["jajaja", "que risa", "vienes al club"]);
        assert_eq!(speaker.question(), None);
        hear(&mut speaker, &["mira eso"]);
        assert_eq!(speaker.language(), None);
        assert!(speaker.question().is_some());
        assert_eq!(speaker.answered(Named::Ours(Language::Spanish)), Some(Language::Spanish));
        // an answer nobody waits for changes nothing
        assert_eq!(speaker.answered(Named::Ours(Language::Portuguese)), None);
        assert_eq!(speaker.language(), Some(Language::Spanish));
        // a known language is not asked about while lines lean to it
        let mut german = Speaker::knowing(Language::German);
        hear(&mut german, &GERMAN);
        assert_eq!(german.question(), None);
    }

    #[test]
    fn a_short_line_is_in_the_known_language_unless_it_says_another() {
        for line in [
            "speedlights kicken",
            "ist ne lobby",
            "handy game testen ? :)",
            "feedback LL forum",
            GERMAN[1],
        ] {
            assert!(in_known_language(line, Language::German), "{line}");
        }
        for line in ["love your hair", "me mandas un tp porfa", "bonsoir", "vienes al club", "спасибо"] {
            assert!(!in_known_language(line, Language::German), "{line}");
        }
        assert!(in_known_language("me mandas un tp porfa", Language::Spanish));
    }

    #[test]
    fn a_line_said_again_tells_nothing_new() {
        let mut speaker = Speaker::default();
        hear(&mut speaker, &["hola guapa", "hola guapa", "hola guapa", "hola guapa"]);
        assert_eq!(speaker.question(), None);
    }

    #[test]
    fn the_models_answer_is_read_whatever_its_shape() {
        assert_eq!(Named::read("Spanish"), Named::Ours(Language::Spanish));
        assert_eq!(Named::read("**German**."), Named::Ours(Language::German));
        assert_eq!(Named::read("Brazilian Portuguese"), Named::Ours(Language::Portuguese));
        assert_eq!(Named::read("Norwegian"), Named::Other);
        assert_eq!(Named::read("English and Spanish"), Named::Unclear);
        assert_eq!(Named::read("The messages are written in"), Named::Unclear);
        assert_eq!(Named::read(""), Named::Unclear);
    }
}
