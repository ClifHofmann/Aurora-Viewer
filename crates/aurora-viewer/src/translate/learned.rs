//! The language each resident writes in, learned from their lines
//! (`aurora_translate::speaker`) and kept for the next sessions in [`FILE`]:
//! an avatar's id, a language code and the day it was last heard, never any
//! chat text. It is learned for each conversation alone, since many write
//! English in a group and their own language in private; where a resident was
//! not heard enough yet, the language last learned of them elsewhere stands. A language chosen by hand in the conversation's menu is a
//! setting (`ConversationRule::peer_language`) and wins over it.
//!
//! The file is its own, not a part of the settings: their backups then hold
//! no list of residents. Several viewers can run at once: a change is made to
//! what the file holds, under a lock (as in login_wait.rs).

use crate::atomic_file::Published;
use aurora_translate::Language;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

/// The learned languages' file, next to `settings.json`.
pub const FILE: &str = "translation_languages.json";

/// The residents kept, those heard last.
const MAX_KEPT: usize = 2000;

/// The conversations kept for each resident, those heard last.
const MAX_PLACES: usize = 16;

/// A known resident's day is written again after this many days: the file is
/// not written each time someone speaks.
const SEEN_EVERY: u64 = 7;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Entry {
    /// The language last learned, in any conversation.
    language: String,
    /// The day it was last heard, counted from 1970.
    #[serde(default)]
    seen: u64,
    /// The language of each conversation ([`place`]).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    places: HashMap<Uuid, Place>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Place {
    language: String,
    #[serde(default)]
    seen: u64,
}

type Entries = HashMap<Uuid, Entry>;

/// A conversation in the file: its id, nil for the nearby chat.
fn place(conversation: Option<Uuid>) -> Uuid {
    conversation.unwrap_or_default()
}

/// The residents' languages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Languages {
    anywhere: HashMap<Uuid, Language>,
    /// By conversation and resident.
    places: HashMap<(Uuid, Uuid), Language>,
}

impl Languages {
    fn of(entries: &Entries) -> Arc<Self> {
        let mut known = Languages::default();
        for (&id, entry) in entries {
            if let Some(language) = Language::from_code(&entry.language) {
                known.anywhere.insert(id, language);
            }
            for (&at, p) in &entry.places {
                if let Some(language) = Language::from_code(&p.language) {
                    known.places.insert((at, id), language);
                }
            }
        }
        Arc::new(known)
    }

    /// The language `resident` writes in `conversation` (None: the nearby
    /// chat), else the one last learned of them elsewhere.
    pub fn of_resident(&self, conversation: Option<Uuid>, resident: Uuid) -> Option<Language> {
        self.learned_in(conversation, resident)
            .or_else(|| self.anywhere.get(&resident).copied())
    }

    /// The language learned in `conversation` itself.
    fn learned_in(&self, conversation: Option<Uuid>, resident: Uuid) -> Option<Language> {
        self.places.get(&(place(conversation), resident)).copied()
    }
}

#[cfg(test)]
impl<const N: usize> From<[(Uuid, Language); N]> for Languages {
    fn from(anywhere: [(Uuid, Language); N]) -> Self {
        Languages {
            anywhere: anywhere.into(),
            places: HashMap::new(),
        }
    }
}

/// A resident heard in a conversation.
#[derive(Clone, Copy, Debug)]
struct Heard {
    conversation: Option<Uuid>,
    resident: Uuid,
    /// None: nothing new, the day alone.
    language: Option<Language>,
    today: u64,
}

impl Heard {
    /// Whether it says something new enough to be written.
    fn is_news(&self, entries: &Entries) -> bool {
        let fresh = |seen: u64| self.today.saturating_sub(seen) < SEEN_EVERY;
        let entry = entries.get(&self.resident);
        let at = entry.and_then(|e| e.places.get(&place(self.conversation)));
        match self.language.map(Language::code) {
            Some(code) => {
                !entry.is_some_and(|e| e.language == code && fresh(e.seen)) || !at.is_some_and(|p| p.language == code && fresh(p.seen))
            }
            None => entry.is_some_and(|e| !fresh(e.seen)) || at.is_some_and(|p| !fresh(p.seen)),
        }
    }

    fn apply(&self, entries: &mut Entries) {
        let at = place(self.conversation);
        if let Some(language) = self.language {
            let code = language.code().to_owned();
            let entry = entries.entry(self.resident).or_insert_with(|| Entry {
                language: String::new(),
                seen: self.today,
                places: HashMap::new(),
            });
            entry.language.clone_from(&code);
            entry.places.insert(
                at,
                Place {
                    language: code,
                    seen: self.today,
                },
            );
            while entry.places.len() > MAX_PLACES {
                let Some(oldest) = entry
                    .places
                    .iter()
                    .min_by_key(|(id, p)| (p.seen, **id != at, **id))
                    .map(|(id, _)| *id)
                else {
                    break;
                };
                entry.places.remove(&oldest);
            }
        }
        if let Some(entry) = entries.get_mut(&self.resident) {
            entry.seen = self.today;
            if let Some(p) = entry.places.get_mut(&at) {
                p.seen = self.today;
            }
        }
        trim(entries);
    }
}

/// What was learned, in this session and the earlier ones.
#[derive(Debug, Default)]
pub struct Learned {
    entries: Entries,
    /// The languages alone, shared with the interface.
    languages: Arc<Languages>,
    /// None: kept in memory alone (the demo, a file that cannot be read).
    path: Option<PathBuf>,
}

impl Learned {
    /// The languages kept at `path`; one that is there but cannot be read is
    /// never written by this session.
    pub fn load(path: PathBuf) -> Self {
        crate::saves::wait_for(&path, crate::saves::BEFORE_READ);
        match read(&path) {
            Ok(entries) => Learned {
                languages: Languages::of(&entries),
                entries,
                path: Some(path),
            },
            Err(e) => {
                log::error!("{FILE} could not be read ({e}): this session never writes it");
                Learned::default()
            }
        }
    }

    /// The language learned of `resident` in `conversation` itself.
    pub fn language(&self, conversation: Option<Uuid>, resident: Uuid) -> Option<Language> {
        self.languages.learned_in(conversation, resident)
    }

    pub fn languages(&self) -> Arc<Languages> {
        self.languages.clone()
    }

    /// `resident` writes in `language` in `conversation`, as heard on `today`
    /// (days since 1970): kept, and written when it says something new.
    pub fn learn(&mut self, conversation: Option<Uuid>, resident: Uuid, language: Language, today: u64) {
        self.change(Heard {
            conversation,
            resident,
            language: Some(language),
            today,
        });
    }

    /// `resident` was heard in `conversation`: what is known of them stays.
    pub fn heard(&mut self, conversation: Option<Uuid>, resident: Uuid, today: u64) {
        self.change(Heard {
            conversation,
            resident,
            language: None,
            today,
        });
    }

    fn change(&mut self, heard: Heard) {
        if !heard.is_news(&self.entries) {
            return;
        }
        heard.apply(&mut self.entries);
        self.languages = Languages::of(&self.entries);
        if let Some(path) = self.path.clone() {
            crate::saves::change(path.clone(), move || {
                if let Err(e) = change_at(&path, heard) {
                    log::warn!("{FILE} not saved: {e}");
                }
            });
        }
    }
}

impl Learned {
    pub fn count(&self) -> usize {
        self.languages.anywhere.len()
    }

    /// Forgets every language, here and in the file.
    pub fn forget(&mut self) {
        self.entries.clear();
        self.languages = Arc::default();
        if let Some(path) = self.path.clone() {
            crate::saves::replace(path.clone(), move || {
                let emptied = path.exists().then(|| lock(&path).and_then(|_lock| write(&path, &Entries::new())));
                if let Some(Err(e)) = emptied {
                    log::warn!("{FILE} not emptied: {e}");
                }
            });
        }
    }
}

/// Lets go of the residents not heard for the longest.
fn trim(entries: &mut Entries) {
    while entries.len() > MAX_KEPT {
        let Some(oldest) = entries.iter().min_by_key(|(id, e)| (e.seen, **id)).map(|(id, _)| *id) else {
            return;
        };
        entries.remove(&oldest);
    }
}

/// The file's entries: none when there is no file; a damaged one is copied
/// aside, and gives what is understood of it.
fn read(path: &Path) -> std::io::Result<Entries> {
    let bytes = match crate::atomic_file::read_published(path) {
        Published::Bytes(bytes) => bytes,
        Published::Absent => return Ok(Entries::new()),
        Published::Refused(e) => return Err(e),
    };
    let read = crate::tolerant::from_slice::<Entries>(&bytes, FILE);
    if read.as_ref().is_none_or(crate::tolerant::Read::repaired) {
        log::warn!("{FILE} is damaged: a copy of it is kept");
        crate::tolerant::backup_bytes(path, bytes);
    }
    Ok(read.map(|r| r.value).unwrap_or_default())
}

fn change_at(path: &Path, heard: Heard) -> std::io::Result<()> {
    let _lock = lock(path)?;
    let mut entries = read(path)?;
    heard.apply(&mut entries);
    write(path, &entries)
}

/// Held while the file is changed: other viewers wait.
fn lock(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    Ok(lock)
}

fn write(path: &Path, entries: &Entries) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(entries).map_err(std::io::Error::other)?;
    crate::atomic_file::write(path, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/unit-test-user-data")
            .join(format!("translation-languages-{}", Uuid::new_v4()))
    }

    #[test]
    fn a_learned_language_is_there_in_the_next_session() {
        let dir = folder();
        let path = dir.join(FILE);
        let (ana, ben) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let mut first = Learned::load(path.clone());
        assert_eq!(first.language(None, ana), None);
        first.learn(None, ana, Language::Spanish, 100);
        // another viewer running at the same time learned someone else
        let mut other = Learned::load(path.clone());
        other.learn(None, ben, Language::German, 100);
        first.learn(None, ana, Language::Italian, 101);
        let next = Learned::load(path.clone());
        assert_eq!(next.language(None, ana), Some(Language::Italian));
        assert_eq!(next.language(None, ben), Some(Language::German));
        assert_eq!(next.count(), 2);
        // only ids, languages and days are written
        let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).expect("the file")).expect("JSON");
        assert_eq!(
            stored[ana.to_string()],
            serde_json::json!({
                "language": "it",
                "seen": 101,
                "places": { Uuid::nil().to_string(): { "language": "it", "seen": 101 } },
            })
        );
        // forgotten in the file too
        first.forget();
        assert_eq!(first.language(None, ana), None);
        assert_eq!(Learned::load(path).count(), 0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn each_conversation_has_its_own_language() {
        let dir = folder();
        std::fs::create_dir_all(&dir).expect("test folder");
        let path = dir.join(FILE);
        let (ana, group) = (Uuid::from_u128(1), Some(Uuid::from_u128(50)));
        let im = Some(ana);
        // a file from before, with one language for each resident
        std::fs::write(
            &path,
            serde_json::json!({ ana.to_string(): { "language": "en", "seen": 90 } }).to_string(),
        )
        .expect("test file");
        let mut learned = Learned::load(path.clone());
        assert_eq!(learned.language(im, ana), None);
        assert_eq!(learned.languages().of_resident(im, ana), Some(Language::English));
        learned.learn(im, ana, Language::German, 100);
        // another viewer running at the same time heard them in the group
        Learned::load(path.clone()).learn(group, ana, Language::English, 100);
        learned.heard(im, ana, 100 + SEEN_EVERY);
        let next = Learned::load(path);
        assert_eq!(next.count(), 1);
        assert_eq!(next.languages().of_resident(im, ana), Some(Language::German));
        assert_eq!(next.languages().of_resident(group, ana), Some(Language::English));
        // where they were not heard: the last one learned
        assert_eq!(next.languages().of_resident(None, ana), Some(Language::English));
        assert_eq!(next.entries[&ana].seen, 100 + SEEN_EVERY);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_conversations_of_a_resident_are_bounded() {
        let mut learned = Learned::default();
        let ana = Uuid::from_u128(1);
        for n in 0..(MAX_PLACES as u128 + 2) {
            learned.learn(Some(Uuid::from_u128(n + 100)), ana, Language::French, n as u64);
        }
        assert_eq!(learned.entries[&ana].places.len(), MAX_PLACES);
        assert_eq!(learned.language(Some(Uuid::from_u128(101)), ana), None);
        assert_eq!(learned.language(Some(Uuid::from_u128(102)), ana), Some(Language::French));
    }

    #[test]
    fn a_damaged_file_is_copied_aside_and_what_is_understood_stays() {
        let dir = folder();
        std::fs::create_dir_all(&dir).expect("test folder");
        let path = dir.join(FILE);
        let ana = Uuid::from_u128(1);
        std::fs::write(&path, b"not json").expect("test file");
        let mut learned = Learned::load(path.clone());
        assert_eq!(learned.language(None, ana), None);
        learned.learn(None, ana, Language::French, 5);
        assert_eq!(Learned::load(path).language(None, ana), Some(Language::French));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_residents_not_heard_for_the_longest_are_let_go() {
        let mut learned = Learned::default();
        for n in 0..(MAX_KEPT as u128 + 3) {
            learned.learn(None, Uuid::from_u128(n + 1), Language::French, n as u64);
        }
        assert_eq!(learned.entries.len(), MAX_KEPT);
        assert_eq!(learned.language(None, Uuid::from_u128(3)), None);
        assert_eq!(learned.language(None, Uuid::from_u128(4)), Some(Language::French));
    }
}
