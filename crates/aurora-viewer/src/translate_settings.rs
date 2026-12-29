// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/lltranslate.cpp
//     Copyright (C) 2010, Linden Research, Inc.
//     originally LGPL 2.1 only
//   newview/app_settings/settings.xml
//     Copyright (C) Linden Research, Inc. and The Phoenix Firestorm Project, Inc.
//     originally the sources' LICENSE (LGPL 2.1)
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! Persisted settings types for local chat translation (`settings.rs`).
//! Kept separate from `translate.rs` so builds without the `translate` Cargo
//! feature still preserve the user's saved translation settings in `settings.json`.
//!
//! They are also kept in a file of their own ([`FILE`]), which wins at the
//! start: a viewer that does not know them (a build of `main`) shares
//! `settings.json` and writes it back without its `translate` part.

use crate::atomic_file::Published;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The translation settings' own file, next to `settings.json`.
pub const FILE: &str = "translation.json";

/// [`FILE`] was there but could not be read at the start: this session never
/// writes it.
static UNREADABLE: AtomicBool = AtomicBool::new(false);

/// The `TranslateLanguage` value that follows the interface language.
pub const DEFAULT_LANGUAGE: &str = "default";

/// Per-conversation override for incoming chat translation (only active while
/// global `Settings::incoming` is enabled).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConversationMode {
    #[default]
    Default,
    Always,
    Never,
}

fn is_default_mode(mode: &ConversationMode) -> bool {
    *mode == ConversationMode::Default
}

/// Per-conversation translation override (`None` / absent = global defaults).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ConversationRule {
    #[serde(default, skip_serializing_if = "is_default_mode")]
    pub mode: ConversationMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_language: Option<String>,
}

impl ConversationRule {
    #[cfg(feature = "translate")]
    pub fn is_empty(&self) -> bool {
        self.mode == ConversationMode::Default && self.peer_language.is_none()
    }
}

/// Preferences › Chat › Translation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// TranslateChat: incoming lines translated (off, as in the Legacy
    /// Viewer).
    pub incoming: bool,
    /// TranslateLanguage: a language code, or "default", the interface's
    /// (LLTranslate::getTranslateLanguage).
    pub language: String,
    /// Incoming languages left untranslated in addition to `language`
    /// (ISO 639-1 codes).
    pub skip_languages: Vec<String>,
    /// Show the translate button beside the conversations' fields and allow
    /// outgoing field translations (Aurora's; on by default when a model is
    /// set).
    pub outgoing: bool,
    /// The language the field's button translates into (Aurora's; the last
    /// one chosen in its menu).
    pub outgoing_language: String,
    /// The language each resident writes in is learned from their lines, for
    /// the "automatic" language of a chat and the model (Aurora's).
    pub recognize: bool,
    /// Its flag beside their name.
    pub flags: bool,
    /// The model file, on this PC; empty: none.
    pub model: String,
    /// The card that offers to download a model was shown and answered:
    /// it never comes again (Preferences keeps its Download button).
    pub download_offered: bool,
    /// Per-conversation overrides (IM / group / conference UUID -> rule).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub conversations: HashMap<uuid::Uuid, ConversationRule>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            incoming: false,
            language: DEFAULT_LANGUAGE.to_owned(),
            skip_languages: Vec::new(),
            outgoing: true,
            outgoing_language: "en".to_owned(),
            recognize: true,
            flags: true,
            model: String::new(),
            download_offered: false,
            conversations: HashMap::new(),
        }
    }
}

impl Settings {
    /// The settings kept in their own file at `path`; `None` when there are
    /// none (those of `settings.json` stay, and make the file at the next
    /// save).
    pub fn kept(path: &Path) -> Option<Settings> {
        let bytes = match crate::atomic_file::read_published(path) {
            Published::Bytes(bytes) => bytes,
            Published::Absent => return None,
            Published::Refused(e) => {
                log::error!("{FILE} could not be read ({e}): this session never writes it");
                UNREADABLE.store(true, Ordering::Relaxed);
                return None;
            }
        };
        let read = serde_json::from_slice(&bytes)
            .ok()
            .and_then(|value| crate::tolerant::from_value::<Settings>(value, FILE));
        if read.as_ref().is_none_or(crate::tolerant::Read::repaired) {
            log::warn!("{FILE} is damaged: a copy of it is kept");
            crate::tolerant::backup_bytes(path, bytes);
        }
        read.map(|read| read.value)
    }

    /// The bytes of the file at `path`; `None` when it is not to be written:
    /// unreadable at the start, or only defaults and no file yet (a viewer
    /// whose user never translated).
    pub fn to_keep(&self, path: &Path) -> Option<Vec<u8>> {
        if UNREADABLE.load(Ordering::Relaxed) || (*self == Settings::default() && !path.exists()) {
            return None;
        }
        serde_json::to_vec_pretty(self)
            .map_err(|e| log::warn!("cannot serialize the translation settings: {e}"))
            .ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{ConversationMode, ConversationRule, Settings};

    /// The per-conversation rules survive a save and a reload of the whole
    /// settings file, in builds with and without the `translate` feature:
    /// a build without it keeps what a build with it saved.
    #[test]
    fn conversation_rules_survive_a_settings_round_trip() {
        let always = uuid::Uuid::from_u128(1);
        let never = uuid::Uuid::from_u128(2);
        let peer = uuid::Uuid::from_u128(3);
        let translate = Settings {
            incoming: true,
            language: "de".into(),
            skip_languages: vec!["fr".into()],
            outgoing: false,
            outgoing_language: "ja".into(),
            recognize: false,
            flags: false,
            model: "models/hy-mt.gguf".into(),
            download_offered: true,
            conversations: [
                (
                    always,
                    ConversationRule {
                        mode: ConversationMode::Always,
                        peer_language: None,
                    },
                ),
                (
                    never,
                    ConversationRule {
                        mode: ConversationMode::Never,
                        peer_language: Some("es".into()),
                    },
                ),
                (
                    peer,
                    ConversationRule {
                        mode: ConversationMode::Default,
                        peer_language: Some("fr".into()),
                    },
                ),
            ]
            .into_iter()
            .collect(),
        };
        let settings = crate::settings::Settings {
            translate,
            ..Default::default()
        };

        let json = serde_json::to_string(&settings).expect("save settings");
        let reloaded = serde_json::from_str::<crate::settings::Settings>(&json)
            .expect("reload settings")
            .sanitized();
        assert_eq!(reloaded.translate, settings.translate);

        // the stored shape: the modes in snake case, a default mode left out
        let stored = serde_json::to_value(&settings.translate).expect("translation settings");
        assert_eq!(stored["conversations"][always.to_string()], serde_json::json!({ "mode": "always" }));
        assert_eq!(
            stored["conversations"][never.to_string()],
            serde_json::json!({ "mode": "never", "peer_language": "es" })
        );
        assert_eq!(
            stored["conversations"][peer.to_string()],
            serde_json::json!({ "peer_language": "fr" })
        );
    }

    /// An empty map is not written, and a file without the key (or without
    /// `translate`) loads the defaults.
    #[test]
    fn no_conversation_rules_leave_no_key() {
        let stored = serde_json::to_value(Settings::default()).expect("translation settings");
        assert!(stored.get("conversations").is_none());
        let old: Settings = serde_json::from_str(r#"{"incoming":true}"#).expect("older translation settings");
        assert!(old.incoming);
        assert!(old.conversations.is_empty());
        let none = serde_json::from_str::<crate::settings::Settings>("{}")
            .expect("settings without translation")
            .sanitized();
        assert_eq!(none.translate, Settings::default());
    }
}
