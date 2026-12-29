//! The language each resident writes in, learned from their lines
//! (`aurora_translate::speaker`) and kept for the next sessions in [`FILE`]:
//! an avatar's id, a language code and the day it was last heard, never any
//! chat text. A language chosen by hand in the conversation's menu is a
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

/// A known resident's day is written again after this many days: the file is
/// not written each time someone speaks.
const SEEN_EVERY: u64 = 7;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Entry {
    language: String,
    /// The day it was last heard, counted from 1970.
    #[serde(default)]
    seen: u64,
}

type Entries = HashMap<Uuid, Entry>;

/// The residents' languages.
pub type Languages = HashMap<Uuid, Language>;

fn languages(entries: &Entries) -> Arc<Languages> {
    let known = entries.iter().filter_map(|(id, e)| Some((*id, Language::from_code(&e.language)?)));
    Arc::new(known.collect())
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
                languages: languages(&entries),
                entries,
                path: Some(path),
            },
            Err(e) => {
                log::error!("{FILE} could not be read ({e}): this session never writes it");
                Learned::default()
            }
        }
    }

    pub fn language(&self, resident: Uuid) -> Option<Language> {
        self.languages.get(&resident).copied()
    }

    pub fn languages(&self) -> Arc<Languages> {
        self.languages.clone()
    }

    /// `resident` writes in `language`, as heard on `today` (days since
    /// 1970): kept, and written when it says something new.
    pub fn learn(&mut self, resident: Uuid, language: Language, today: u64) {
        let entry = Entry {
            language: language.code().to_owned(),
            seen: today,
        };
        if self
            .entries
            .get(&resident)
            .is_some_and(|e| e.language == entry.language && today.saturating_sub(e.seen) < SEEN_EVERY)
        {
            return;
        }
        self.entries.insert(resident, entry.clone());
        trim(&mut self.entries);
        self.languages = languages(&self.entries);
        if let Some(path) = self.path.clone() {
            crate::saves::change(path.clone(), move || {
                if let Err(e) = change_at(&path, resident, entry) {
                    log::warn!("{FILE} not saved: {e}");
                }
            });
        }
    }
}

impl Learned {
    pub fn count(&self) -> usize {
        self.languages.len()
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

fn change_at(path: &Path, resident: Uuid, entry: Entry) -> std::io::Result<()> {
    let _lock = lock(path)?;
    let mut entries = read(path)?;
    entries.insert(resident, entry);
    trim(&mut entries);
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
        assert_eq!(first.language(ana), None);
        first.learn(ana, Language::Spanish, 100);
        // another viewer running at the same time learned someone else
        let mut other = Learned::load(path.clone());
        other.learn(ben, Language::German, 100);
        first.learn(ana, Language::Italian, 101);
        let next = Learned::load(path.clone());
        assert_eq!(next.language(ana), Some(Language::Italian));
        assert_eq!(next.language(ben), Some(Language::German));
        assert_eq!(next.count(), 2);
        // only an id, a language and a day are written
        let stored: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).expect("the file")).expect("JSON");
        assert_eq!(stored[ana.to_string()], serde_json::json!({ "language": "it", "seen": 101 }));
        // forgotten in the file too
        first.forget();
        assert_eq!(first.language(ana), None);
        assert_eq!(Learned::load(path).count(), 0);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_damaged_file_is_copied_aside_and_what_is_understood_stays() {
        let dir = folder();
        std::fs::create_dir_all(&dir).expect("test folder");
        let path = dir.join(FILE);
        let ana = Uuid::from_u128(1);
        std::fs::write(&path, b"not json").expect("test file");
        let mut learned = Learned::load(path.clone());
        assert_eq!(learned.language(ana), None);
        learned.learn(ana, Language::French, 5);
        assert_eq!(Learned::load(path).language(ana), Some(Language::French));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_residents_not_heard_for_the_longest_are_let_go() {
        let mut learned = Learned::default();
        for n in 0..(MAX_KEPT as u128 + 3) {
            learned.learn(Uuid::from_u128(n + 1), Language::French, n as u64);
        }
        assert_eq!(learned.entries.len(), MAX_KEPT);
        assert_eq!(learned.language(Uuid::from_u128(3)), None);
        assert_eq!(learned.language(Uuid::from_u128(4)), Some(Language::French));
    }
}
