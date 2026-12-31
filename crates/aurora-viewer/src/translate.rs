// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/llimview.cpp,
//   newview/lltranslate.cpp,
//   newview/llviewermessage.cpp
//     Copyright (C) 2010, Linden Research, Inc.
//     originally LGPL 2.1 only
//   newview/llimprocessing.cpp
//     Copyright (C) 2018, Linden Research, Inc.
//     originally LGPL 2.1 only
//   newview/app_settings/settings.xml
//     Copyright (C) Linden Research, Inc. and The Phoenix Firestorm Project, Inc.
//     originally the sources' LICENSE (LGPL 2.1)
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! Local chat translation (a POC): the settings, what a run uses
//! (`AURORA_TRANSLATE_MODEL`, the demo), which lines are translated, and the
//! worker of `aurora-translate` the app drives each frame. The interface is
//! `ui/chat/translation.rs`.
//!
//! Incoming lines follow the Legacy Viewer (`TranslateChat`,
//! process_chat_from_simulator in indra/newview/llviewermessage.cpp,
//! LLIMModel::addMessage in llimview.cpp): the nearby chat of residents and
//! objects, IMs, group chats and conferences, never the system's lines nor
//! the announcements. Deliberate differences:
//! - our own lines are not translated (the Legacy Viewer translates them
//!   too): 1.5 to 3 s of CPU a line, for a text we wrote;
//! - nor the lines detected as already in the target language (whatlang,
//!   before the model), nor the scripts' error lines (machine text);
//! - only the lines that arrive after translation is turned on, in this
//!   session (an IM kept while we were offline is older);
//! - the line shows at once, its translation under it when it comes
//!   (`ui/chat/translation.rs`).
//!
//! The language each resident writes in is learned from their lines
//! (`Service::hear`, `learned.rs`) in each conversation, whichever of the two directions is on.
//! It is what the field's button translates into in a private conversation
//! whose language was not chosen by hand, and it tells the model, and the
//! lines left untranslated, what a short line does not say by itself.
//!
//! The model is loaded with the first line or field translation after a
//! model file is set, and dropped when "Translate incoming chat" goes off;
//! with it off, the field's button keeps the model for `OUTGOING_KEEP`
//! after its last use. A model is downloaded only when the user picks one
//! of the catalogue (`catalog.rs`, `download.rs`) in Preferences, offered
//! once by a card when translation is used without one
//! (`ui/translate_offer.rs`).

pub mod catalog;
pub mod download;
pub mod learned;

pub use crate::translate_settings::{ConversationMode, ConversationRule, DEFAULT_LANGUAGE, Settings};

use crate::ui::chat::translation::{Ask, LineKey, Status, Translations};
use crate::world::{ChatKind, ChatLine, Origin, World};
use aurora_net::ChatType;
use aurora_translate::speaker::{Named, Speaker};
use aurora_translate::{Config, Event, Kind, Language, Outcome, Request, Translator};
use learned::Learned;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

/// Normalizes unknown language codes and removes empty per-conversation rules.
pub fn sanitize_settings(s: &mut Settings) {
    if s.language != DEFAULT_LANGUAGE && Language::from_code(&s.language).is_none() {
        s.language = DEFAULT_LANGUAGE.to_owned();
    }
    let mut skip = Vec::with_capacity(s.skip_languages.len());
    for code in std::mem::take(&mut s.skip_languages) {
        if let Some(lang) = Language::from_code(&code) {
            let canonical = lang.code().to_owned();
            if !skip.contains(&canonical) {
                skip.push(canonical);
            }
        }
    }
    s.skip_languages = skip;
    if Language::from_code(&s.outgoing_language).is_none() {
        s.outgoing_language = Language::English.code().to_owned();
    }
    s.conversations.retain(|_, rule| {
        rule.peer_language = rule
            .peer_language
            .as_deref()
            .and_then(Language::from_code)
            .map(|l| l.code().to_owned());
        !rule.is_empty()
    });
}

/// The language incoming lines go into: the setting's, or the interface's
/// (`aurora_i18n::grid_language`, its first subtag), English for an
/// interface language outside the 16.
pub fn target(setting: &str, interface: &str) -> Language {
    let code = if setting.is_empty() || setting == DEFAULT_LANGUAGE {
        interface
    } else {
        setting
    };
    Language::from_code(code).unwrap_or(Language::English)
}

/// The variables of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Env {
    /// `AURORA_TRANSLATE_MODEL`: the model file for this run.
    pub model: Option<PathBuf>,
    /// `AURORA_TRANSLATE_TOKENIZER`: a `tokenizer.json` for this run.
    pub tokenizer: Option<PathBuf>,
    /// `AURORA_DEMO_TRANSLATE`: the demo's scenario.
    pub demo: Option<String>,
    /// `AURORA_TRANSLATE_DOWNLOAD_BASE`: the models downloaded from a server
    /// of this PC (`download::test_base`).
    pub download_base: Option<String>,
    /// `AURORA_TRANSLATE_MODELS_DIR`: the folder models are downloaded to.
    pub models_dir: Option<PathBuf>,
}

impl Env {
    pub fn get() -> &'static Env {
        static ENV: std::sync::OnceLock<Env> = std::sync::OnceLock::new();
        ENV.get_or_init(|| {
            let path = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
            let base = std::env::var(download::BASE_VARIABLE).ok().filter(|v| !v.trim().is_empty());
            let download_base = base.as_deref().and_then(download::test_base);
            if base.is_some() && download_base.is_none() {
                log::warn!("translation: {} ignored: not a server of this PC", download::BASE_VARIABLE);
            }
            Env {
                model: path("AURORA_TRANSLATE_MODEL"),
                tokenizer: path("AURORA_TRANSLATE_TOKENIZER"),
                demo: std::env::var("AURORA_DEMO_TRANSLATE").ok().filter(|v| !v.is_empty()),
                download_base,
                models_dir: path("AURORA_TRANSLATE_MODELS_DIR"),
            }
        })
    }
}

/// The folder models are downloaded to in this run.
pub fn models_dir(env: &Env) -> PathBuf {
    env.models_dir.clone().unwrap_or_else(crate::settings::translate_models_dir)
}

/// Effective per-conversation override.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectiveConversation {
    pub mode: ConversationMode,
    pub peer_language: Option<Language>,
}

/// What a run uses: the settings, with the variables of this launch over
/// them (never written to the settings).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    pub incoming: bool,
    pub target: Language,
    pub skip_languages: Vec<Language>,
    pub outgoing: bool,
    pub outgoing_language: Language,
    pub conversations: HashMap<uuid::Uuid, EffectiveConversation>,
    pub model: Option<PathBuf>,
    pub tokenizer: Option<PathBuf>,
    /// The model comes from `AURORA_TRANSLATE_MODEL`.
    pub model_from_env: bool,
    /// The residents' languages are learned, and their flags shown.
    pub recognize: bool,
    pub flags: bool,
    /// The languages learned are kept for the next sessions (not in the
    /// demo, whose residents are made up).
    pub remember: bool,
}

pub fn effective(s: &Settings, demo: bool, env: &Env, interface: &str) -> Effective {
    let set = s.model.trim();
    let model = env.model.clone().or_else(|| (!set.is_empty()).then(|| PathBuf::from(set)));
    let target = target(&s.language, interface);
    let mut skip_languages = Vec::with_capacity(s.skip_languages.len());
    for code in &s.skip_languages {
        if let Some(lang) = Language::from_code(code)
            && lang != target
            && !skip_languages.contains(&lang)
        {
            skip_languages.push(lang);
        }
    }
    let conversations = s
        .conversations
        .iter()
        .filter_map(|(&id, rule)| {
            let eff = EffectiveConversation {
                mode: rule.mode,
                peer_language: rule.peer_language.as_deref().and_then(Language::from_code),
            };
            (eff.mode != ConversationMode::Default || eff.peer_language.is_some()).then_some((id, eff))
        })
        .collect();
    Effective {
        // AURORA_DEMO_TRANSLATE turns incoming and outgoing on for the demo's
        // run alone
        incoming: s.incoming || (demo && env.demo.is_some()),
        target,
        skip_languages,
        outgoing: s.outgoing || (demo && env.demo.is_some()),
        outgoing_language: Language::from_code(&s.outgoing_language).unwrap_or(Language::English),
        conversations,
        model,
        tokenizer: env.tokenizer.clone(),
        model_from_env: env.model.is_some(),
        recognize: s.recognize,
        flags: s.flags,
        remember: !demo,
    }
}

/// Why a line is not translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// Read back from a transcript or the chat server.
    History,
    Blocked,
    Own,
    /// The viewer's lines, the announcements, the cards.
    Notice,
    /// llInstantMessage: the Legacy Viewer shows it in the nearby chat
    /// without translating it (IM_FROM_TASK, indra/newview/llimprocessing.cpp).
    ObjectIm,
    /// A script's error (DEBUG_CHANNEL): machine text.
    ScriptError,
    Empty,
    /// Detected as the target language already.
    InTarget,
    /// Detected as a language the user chose not to translate.
    IgnoredLanguage,
}

/// Whether a line is translated into `target`, and why not.
#[cfg(test)]
pub fn skip(line: &ChatLine, target: Language, ignored: &[Language]) -> Option<Skip> {
    skip_with_mode(line, target, ignored, ConversationMode::Default, None)
}

/// [`skip`] with a per-conversation override (`ConversationMode::Never` skips
/// every line; `ConversationMode::Always` skips only non-chat / empty lines,
/// never by detected language). `known`: the language its writer is known to
/// use, which a line too short to be sure of is in unless it says another
/// (`speaker::in_known_language`).
pub fn skip_with_mode(
    line: &ChatLine,
    target: Language,
    ignored: &[Language],
    mode: ConversationMode,
    known: Option<Language>,
) -> Option<Skip> {
    if line.origin != Origin::Live {
        return Some(Skip::History);
    }
    if line.blocked {
        return Some(Skip::Blocked);
    }
    match line.kind {
        ChatKind::Own(_) => return Some(Skip::Own),
        ChatKind::System | ChatKind::Invite(_) | ChatKind::InventoryOffer(_) | ChatKind::Payment(_) => return Some(Skip::Notice),
        ChatKind::ObjectIm => return Some(Skip::ObjectIm),
        ChatKind::Object(ChatType::Debug) => return Some(Skip::ScriptError),
        ChatKind::Local(_) | ChatKind::Object(_) | ChatKind::Im => {}
    }
    if !aurora_translate::lang::has_translatable_text(&line.text) {
        return Some(Skip::Empty);
    }
    match mode {
        ConversationMode::Never => Some(Skip::IgnoredLanguage),
        ConversationMode::Always => None,
        ConversationMode::Default => match aurora_translate::lang::confident_from(&line.text, known)
            .or_else(|| known.filter(|&k| aurora_translate::speaker::in_known_language(&line.text, k)))
        {
            Some(lang) if lang == target => Some(Skip::InTarget),
            Some(lang) if ignored.contains(&lang) => Some(Skip::IgnoredLanguage),
            _ => None,
        },
    }
}

/// Where the reading of each conversation's lines stands: the lines are
/// numbered by their `LineClock`, read once each, from when translation was
/// turned on.
#[derive(Debug, Default)]
pub struct Scan {
    since: Option<SystemTime>,
    /// By conversation (None: the nearby chat): the clock's token and the
    /// number of the next line to read.
    read: HashMap<Option<uuid::Uuid>, (u64, u64)>,
}

impl Scan {
    pub fn start(&mut self, now: SystemTime) {
        if self.since.is_none() {
            self.since = Some(now);
            self.read.clear();
        }
    }

    pub fn stop(&mut self) {
        self.since = None;
        self.read.clear();
    }

    /// The lines of a conversation not read yet. A new conversation, or one
    /// renumbered (history put in), is read from its start: the lines older
    /// than the start of the scan are left, the ones read already are known
    /// by their key (`Service::known`).
    pub fn take<'a>(
        &mut self,
        conversation: Option<uuid::Uuid>,
        lines: &'a VecDeque<ChatLine>,
        clock: crate::world::transcripts::LineClock,
    ) -> impl Iterator<Item = &'a ChatLine> + use<'a> {
        let since = self.since;
        let end = clock.first + lines.len() as u64;
        let from = match (since, self.read.get(&conversation)) {
            (None, _) => end,
            (Some(_), Some(&(token, next))) if token == clock.token => next,
            _ => clock.first,
        };
        if since.is_some() {
            self.read.insert(conversation, (clock.token, end));
        }
        let skip = from.saturating_sub(clock.first).min(lines.len() as u64) as usize;
        lines.iter().skip(skip).filter(move |l| since.is_some_and(|s| l.time >= s))
    }

    /// Forgets the conversations that closed.
    pub fn retain(&mut self, open: impl Fn(&Option<uuid::Uuid>) -> bool) {
        self.read.retain(|k, _| open(k));
    }
}

/// Whether translation is `used` (incoming on, a field's request) with no
/// model file: none `set`, or not `there` (asked only then: the disk is
/// read at most once a second). A model of `AURORA_TRANSLATE_MODEL` is the
/// run's own choice: never offered another.
fn needs_model(used: bool, from_env: bool, set: bool, there: impl FnOnce() -> bool) -> bool {
    used && !from_env && (!set || !there())
}

/// Request ids, unique in the run (never 0).
pub fn next_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// With "Translate incoming chat" off, the model stays this long after the
/// field's button last used it.
pub const OUTGOING_KEEP: Duration = Duration::from_secs(10 * 60);

/// A dropped model's pool threads end on their own: their heaps are given
/// back (`allocator::collect`, which takes the heaps of the threads that
/// ended) this long after.
const RELEASE_AFTER: Duration = Duration::from_secs(1);

/// The lines asked or answered, so that none is asked twice.
const MAX_KNOWN: usize = 4096;

/// The residents whose last lines are kept in memory, those heard last.
const MAX_SPEAKERS: usize = 512;

/// Who spoke last in each conversation (None: the nearby chat), the latest
/// first.
pub type Spoken = HashMap<Option<uuid::Uuid>, VecDeque<uuid::Uuid>>;

/// The residents kept of a conversation in [`Spoken`].
const MAX_SPOKEN: usize = 24;

/// The working set and private bytes of the process, for the log.
fn memory() -> String {
    match crate::sys_probe::process_memory() {
        Some(m) => format!(
            "working set {} MiB, private {} MiB",
            m.working_set / (1024 * 1024),
            m.private / (1024 * 1024)
        ),
        None => "memory unknown".to_owned(),
    }
}

/// A resident in a conversation (None: the nearby chat).
type SpeakerKey = (Option<uuid::Uuid>, uuid::Uuid);

/// The app's side of the translation.
#[derive(Default)]
pub struct Service {
    translator: Option<Translator>,
    scan: Scan,
    /// Incoming requests under way: their conversation, line key, and text.
    incoming: HashMap<u64, (Option<uuid::Uuid>, LineKey, String)>,
    /// Every line asked (answered or not), oldest first.
    known: HashMap<LineKey, bool>,
    order: VecDeque<LineKey>,
    last_outgoing: Option<Instant>,
    /// Where the reading of the lines for their language stands: on its own,
    /// since it goes on with "Translate incoming chat" off.
    heard: Scan,
    /// The residents heard in this session in each conversation, with their
    /// last line's time there.
    speakers: HashMap<SpeakerKey, (SystemTime, Speaker)>,
    /// Those who spoke and whose language the model may have to say.
    doubtful: VecDeque<SpeakerKey>,
    /// The request that asks the model for a resident's language.
    question: Option<(u64, SpeakerKey)>,
    /// The model is not one to ask (`Engine::names_languages`).
    names_nothing: bool,
    /// The languages learned, read at the first use.
    learned: Option<Learned>,
    /// The memory before the model's load, and whether its first
    /// translation (which packs the weights) was logged.
    before_load: Option<String>,
    first_logged: bool,
    configured: Option<Config>,
    /// The outgoing language chosen in the button's menu in the demo, for
    /// the session alone (`app/translate.rs`).
    pub session_outgoing: Option<Language>,
    /// Per-conversation overrides chosen in the demo, for the session alone.
    pub session_conversations: HashMap<uuid::Uuid, EffectiveConversation>,
    /// `AURORA_DEMO_TRANSLATE=…:off`: "Translate incoming chat" off from a
    /// frame of the scenario, for the run (the model is dropped).
    pub demo_off: bool,
    /// Whether the model file is there, and when that was last asked: the
    /// file system is read at most once a second (a share or a sleeping
    /// disk must not hold the frame).
    file_check: Option<(PathBuf, Instant, bool)>,
    /// When the memory of a dropped model is given back to the system
    /// from this thread (`RELEASE_AFTER`).
    release_at: Option<Instant>,
    /// The download of a catalogue model (`download.rs`), polled each frame
    /// by the app whatever the screen.
    pub download: download::Downloader,
    /// In the demo, the model downloaded in this run: used for the run
    /// alone, never written to the settings.
    pub session_model: Option<PathBuf>,
    /// Translation was used this frame (incoming on, a field's request)
    /// with no model file there: the card that offers a download is due,
    /// unless it was answered before.
    needs_model: bool,
    /// `AURORA_DEMO_TRANSLATE=…:offer`: the card shown for the run,
    /// whatever was answered before.
    pub demo_offer: bool,
    /// In-flight licence text fetch for the DLSS-style licence modal.
    pub license_fetch: Option<(
        &'static catalog::Model,
        tokio::sync::oneshot::Receiver<Result<String, download::Failure>>,
    )>,
}

impl Service {
    /// One frame: the worker follows the settings, new lines are asked,
    /// answers are handed to the interface. Never waits.
    pub fn frame(&mut self, world: &World, ui: &mut Translations, eff: &Effective, ctx: &egui::Context) {
        if !eff.outgoing {
            self.last_outgoing = None;
            ui.cancel_outgoing();
        }
        let config = eff.model.as_ref().map(|model| Config {
            model: model.clone(),
            tokenizer: eff.tokenizer.clone(),
        });
        let has_outgoing_ask = eff.outgoing && ui.asks.iter().any(|a| matches!(a, Ask::Translate { .. }));
        let outgoing =
            eff.outgoing && (has_outgoing_ask || ui.any_busy() || self.last_outgoing.is_some_and(|t| t.elapsed() < OUTGOING_KEEP));
        let wanted = config.filter(|_| eff.incoming || outgoing);
        if wanted.is_some() && self.translator.is_none() {
            let wake = ctx.clone();
            // (the memory the model leaves goes back to the system: the
            // worker's own heap, and those of its pool's ended threads)
            match Translator::start(move || wake.request_repaint(), crate::allocator::collect) {
                Ok(t) => self.translator = Some(t),
                Err(e) => log::warn!("translation: the worker thread cannot start ({e})"),
            }
        }
        if self.configured != wanted {
            match &wanted {
                Some(c) => log::info!(
                    "translation: model {} ({}), {}",
                    c.model.display(),
                    if eff.model_from_env {
                        "AURORA_TRANSLATE_MODEL"
                    } else if self.session_model.is_some() && self.session_model == eff.model {
                        "downloaded in this run"
                    } else {
                        "Preferences"
                    },
                    memory()
                ),
                None if self.configured.is_some() => log::info!("translation: off"),
                None => {}
            }
            self.before_load = None;
            self.first_logged = false;
            self.names_nothing = false;
            self.configured = wanted.clone();
        }
        if let Some(t) = &self.translator {
            t.configure(wanted.clone());
        }

        // who writes in which language
        if eff.recognize && eff.model.is_some() && (eff.incoming || eff.outgoing) {
            self.heard.start(SystemTime::now());
            self.hear(world, &mut ui.spoken, eff.remember);
            self.ask_language();
            ui.learned = self.learned.as_ref().map(Learned::languages).unwrap_or_default();
        } else {
            self.heard.stop();
            ui.spoken.clear();
            ui.learned = Default::default();
        }
        ui.flags = eff.flags;
        ui.reader = eff.target;

        // the lines come in
        if eff.incoming && wanted.is_some() {
            if !self.incoming.is_empty() {
                let cancelled: Vec<u64> = self
                    .incoming
                    .iter()
                    .filter(|(_, (conv, _, _))| {
                        conv.and_then(|id| eff.conversations.get(&id))
                            .is_some_and(|c| c.mode == ConversationMode::Never)
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for id in cancelled {
                    if let Some(t) = &self.translator {
                        t.cancel(id);
                    }
                    if let Some((_, key, _)) = self.incoming.remove(&id) {
                        self.known.remove(&key);
                    }
                }
            }
            self.scan.start(SystemTime::now());
            self.read_lines(world, ui, eff.target, &eff.skip_languages, &eff.conversations);
        } else {
            self.scan.stop();
            if !self.incoming.is_empty() {
                if let Some(t) = &self.translator {
                    for &id in self.incoming.keys() {
                        t.cancel(id);
                    }
                }
                for (_, (_, key, _)) in self.incoming.drain() {
                    self.known.remove(&key);
                }
            }
        }

        // the fields' requests
        let asks = std::mem::take(&mut ui.asks);
        let asked = eff.outgoing && asks.iter().any(|a| matches!(a, Ask::Translate { .. }));
        if asked {
            self.note_load();
        }
        let model = eff.model.clone();
        self.needs_model = needs_model(eff.incoming || asked, eff.model_from_env, model.is_some(), || {
            model.as_deref().is_some_and(|m| self.model_exists(m))
        });
        for ask in asks {
            match (ask, &self.translator) {
                (Ask::Translate { id, text, target }, Some(t)) if eff.outgoing && wanted.is_some() => {
                    self.last_outgoing = Some(Instant::now());
                    t.submit(Request {
                        id,
                        kind: Kind::Outgoing,
                        text,
                        target,
                        skip: Vec::new(),
                        known: None,
                    });
                }
                (Ask::Translate { id, .. }, _) => ui.outgoing_done(id, Err(())),
                (Ask::Cancel(id), Some(t)) => t.cancel(id),
                (Ask::Cancel(_), None) => {}
            }
        }

        // the answers
        if let Some(t) = &self.translator {
            for event in t.poll() {
                self.answer(event, ui, eff.incoming, &eff.conversations);
            }
        }
        // the memory of the pool's threads that ended with the model
        if self.release_at.is_some_and(|at| Instant::now() >= at) {
            self.release_at = None;
            crate::allocator::collect();
            log::info!("translation: memory given back, {}", memory());
        }

        ui.target = eff.incoming.then_some(eff.target);
        ui.incoming_enabled = eff.incoming;
        ui.button = eff.outgoing && eff.model.is_some();
        ui.outgoing = eff.outgoing_language;
        ui.conversations.clone_from(&eff.conversations);
    }

    /// The languages learned, read from their file at the first use.
    fn learned(slot: &mut Option<Learned>, remember: bool) -> &mut Learned {
        slot.get_or_insert_with(|| {
            if remember {
                Learned::load(crate::settings::config_dir().join(learned::FILE))
            } else {
                Learned::default()
            }
        })
    }

    /// How many residents' languages are known, for Preferences.
    pub fn languages_known(&mut self, eff: &Effective) -> usize {
        Self::learned(&mut self.learned, eff.remember).count()
    }

    /// Forgets the languages learned, and the lines heard for them.
    pub fn forget_languages(&mut self, eff: &Effective) {
        Self::learned(&mut self.learned, eff.remember).forget();
        self.speakers.clear();
        self.doubtful.clear();
        self.question = None;
    }

    /// Hears the residents' new lines, before any is left out for its
    /// language: those in the target language tell theirs too.
    fn hear(&mut self, world: &World, spoken: &mut Spoken, remember: bool) {
        let learned = Self::learned(&mut self.learned, remember);
        let today = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() / 86_400);
        let nearby = std::iter::once((None, &world.chat, world.chat_clock));
        let ims = world.social.ims.iter().map(|s| (Some(s.other), &s.lines, s.clock));
        for (conversation, lines, clock) in nearby.chain(ims) {
            for line in self.heard.take(conversation, lines, clock) {
                if !matches!(line.kind, ChatKind::Local(_) | ChatKind::Im)
                    || line.origin != Origin::Live
                    || line.blocked
                    || line.source.is_nil()
                {
                    continue;
                }
                let id = line.source;
                let key = (conversation, id);
                let (last, speaker) = self.speakers.entry(key).or_insert_with(|| {
                    learned.heard(conversation, id, today);
                    // (their language elsewhere says nothing of this one)
                    let known = learned.language(conversation, id);
                    (line.time, known.map_or_else(Speaker::default, Speaker::knowing))
                });
                // a conversation renumbered is read again from its start
                if line.time < *last {
                    continue;
                }
                *last = line.time;
                let here = spoken.entry(conversation).or_default();
                if here.front() != Some(&id) {
                    here.retain(|other| *other != id);
                    here.push_front(id);
                    here.truncate(MAX_SPOKEN);
                }
                if let Some(language) = speaker.hear(&line.text) {
                    log::info!("translation: a resident's language learned ({})", language.code());
                    learned.learn(conversation, id, language, today);
                } else if !self.doubtful.contains(&key) {
                    self.doubtful.push_back(key);
                }
            }
        }
        let open = |c: &Option<uuid::Uuid>| c.is_none_or(|id| world.social.ims.iter().any(|s| s.other == id));
        self.heard.retain(open);
        spoken.retain(|c, _| open(c));
        while self.speakers.len() > MAX_SPEAKERS {
            let Some(oldest) = self.speakers.iter().min_by_key(|(_, (last, _))| *last).map(|(key, _)| *key) else {
                break;
            };
            self.speakers.remove(&oldest);
        }
    }

    /// Puts the lines of one resident to the model, when they leave the
    /// language unclear: with the model loaded already and nothing to
    /// translate, one resident at a time.
    fn ask_language(&mut self) {
        if self.names_nothing {
            self.doubtful.clear();
        }
        if self.doubtful.is_empty() || self.question.is_some() {
            return;
        }
        let Some(t) = &self.translator else {
            return;
        };
        if t.status() != aurora_translate::Status::Ready || t.pending() > 0 {
            return;
        }
        while let Some(key) = self.doubtful.pop_front() {
            if let Some(text) = self.speakers.get_mut(&key).and_then(|(_, s)| s.question()) {
                let id = next_id();
                self.question = Some((id, key));
                t.submit(Request {
                    id,
                    kind: Kind::Language,
                    text,
                    target: Language::English,
                    skip: Vec::new(),
                    known: None,
                });
                return;
            }
        }
    }

    /// The model's answer to `ask_language`.
    fn language_named(&mut self, request: u64, outcome: &Outcome) {
        let Some((_, key)) = self.question.take_if(|(id, _)| *id == request) else {
            return;
        };
        let named = match outcome {
            Outcome::Named(Some(named)) => *named,
            Outcome::Named(None) => {
                self.names_nothing = true;
                Named::Unclear
            }
            _ => Named::Unclear,
        };
        if let Some((last, speaker)) = self.speakers.get_mut(&key)
            && let Some(language) = speaker.answered(named)
            && let Some(learned) = &mut self.learned
        {
            log::info!("translation: a resident's language learned from the model ({})", language.code());
            let day = last.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
            learned.learn(key.0, key.1, language, day);
        }
    }

    /// The memory before the model's load, when it loads now.
    fn note_load(&mut self) {
        if self.before_load.is_none()
            && self
                .translator
                .as_ref()
                .is_some_and(|t| t.status() == aurora_translate::Status::Idle)
        {
            self.before_load = Some(memory());
        }
    }

    fn read_lines(
        &mut self,
        world: &World,
        ui: &mut Translations,
        target: Language,
        skip_languages: &[Language],
        conversations: &HashMap<uuid::Uuid, EffectiveConversation>,
    ) {
        let mut ask = Vec::new();
        let learned = ui.learned.clone();
        {
            let mut read = |conversation: Option<uuid::Uuid>, lines, clock| {
                let mode = conversation
                    .and_then(|id| conversations.get(&id))
                    .map_or(ConversationMode::Default, |r| r.mode);
                for line in self.scan.take(conversation, lines, clock) {
                    let key = LineKey::of(line, target);
                    if ui.has(&key) || self.known.contains_key(&key) {
                        continue;
                    }
                    let known = learned.of_resident(conversation, line.source);
                    match skip_with_mode(line, target, skip_languages, mode, known) {
                        None => ask.push((conversation, key, line.text.clone(), mode == ConversationMode::Always, known)),
                        Some(Skip::InTarget | Skip::IgnoredLanguage) => {
                            self.known.insert(key, true);
                            self.order.push_back(key);
                        }
                        Some(_) => {}
                    }
                }
            };
            read(None, &world.chat, world.chat_clock);
            for s in &world.social.ims {
                read(Some(s.other), &s.lines, s.clock);
            }
        }
        self.scan
            .retain(|c| c.is_none_or(|id| world.social.ims.iter().any(|s| s.other == id)));
        if !ask.is_empty() {
            self.note_load();
        }
        let Some(t) = &self.translator else {
            return;
        };
        for (conversation, key, text, always, known) in ask {
            if self.known.contains_key(&key) {
                continue;
            }
            let id = next_id();
            self.known.insert(key, false);
            self.order.push_back(key);
            self.incoming.insert(id, (conversation, key, text.clone()));
            t.submit(Request {
                id,
                kind: Kind::Incoming,
                text,
                target,
                skip: if always { Vec::new() } else { skip_languages.to_vec() },
                known,
            });
        }
        while self.order.len() > MAX_KNOWN {
            if let Some(old) = self.order.pop_front() {
                self.known.remove(&old);
            }
        }
    }

    fn answer(
        &mut self,
        event: Event,
        ui: &mut Translations,
        incoming_enabled: bool,
        conversations: &HashMap<uuid::Uuid, EffectiveConversation>,
    ) {
        match event {
            Event::Loaded { elapsed, tokenizer } => {
                log::info!(
                    "translation: model loaded in {} ms (tokenizer: {}), {} (before: {})",
                    elapsed.as_millis(),
                    match tokenizer {
                        aurora_translate::engine::TokenizerSource::File(p) => p.display().to_string(),
                        aurora_translate::engine::TokenizerSource::Gguf => "the model file's own".to_owned(),
                        aurora_translate::engine::TokenizerSource::GgufInsteadOf(p) => {
                            format!("the model file's own; {} left out, another model's", p.display())
                        }
                    },
                    memory(),
                    self.before_load.as_deref().unwrap_or("not measured")
                );
            }
            Event::Unloaded => {
                log::info!("translation: model dropped, {}", memory());
                self.first_logged = false;
                self.before_load = None;
                self.release_at = Some(Instant::now() + RELEASE_AFTER);
            }
            Event::Done { id, kind, outcome, timing } => {
                // (no chat text in the log: the outcome and the timings)
                let timing = timing.map_or_else(String::new, |t| {
                    format!(
                        ", {} + {} tokens, first token {} ms, {} ms in all",
                        t.prompt_tokens,
                        t.generated_tokens,
                        t.first_token.as_millis(),
                        t.total.as_millis()
                    )
                });
                let what = match kind {
                    Kind::Incoming => "line",
                    Kind::Outgoing => "field",
                    Kind::Language => "language",
                };
                match &outcome {
                    Outcome::Translated(_) => log::info!("translation {id} ({what}): shown{timing}"),
                    Outcome::Discarded(why) => log::info!("translation {id} ({what}): not shown, {}{timing}", why.reason()),
                    Outcome::Named(_) => log::debug!("translation {id} ({what}): answered"),
                    Outcome::Failed(why) => log::warn!("translation {id} ({what}): failed ({why})"),
                    Outcome::Dropped => log::debug!("translation {id} ({what}): dropped"),
                }
                if !self.first_logged && matches!(outcome, Outcome::Translated(_) | Outcome::Discarded(_)) {
                    self.first_logged = true;
                    log::info!("translation: after the first line (weights packed), {}", memory());
                }
                match kind {
                    Kind::Incoming => {
                        let Some((conv, key, original)) = self.incoming.remove(&id) else {
                            return;
                        };
                        let blocked = conv
                            .and_then(|cid| conversations.get(&cid))
                            .is_some_and(|c| c.mode == ConversationMode::Never);
                        if !incoming_enabled || blocked {
                            self.known.remove(&key);
                            return;
                        }
                        match outcome {
                            Outcome::Translated(text) => ui.show(key, original, text),
                            // asked again if it comes again
                            Outcome::Dropped | Outcome::Failed(_) => {
                                self.known.remove(&key);
                            }
                            Outcome::Discarded(_) | Outcome::Named(_) => {}
                        }
                    }
                    Kind::Language => self.language_named(id, &outcome),
                    Kind::Outgoing => ui.outgoing_done(
                        id,
                        match outcome {
                            Outcome::Translated(text) => Ok(text),
                            _ => Err(()),
                        },
                    ),
                }
            }
        }
    }

    /// Translation is used without a model file: the card that offers a
    /// download may show (`app/translate.rs`).
    pub fn needs_model(&self) -> bool {
        self.needs_model && !self.download.running()
    }

    /// What Preferences says, while it is open.
    pub fn status(&mut self, eff: &Effective) -> Status {
        let Some(model) = &eff.model else {
            return Status::NoModel;
        };
        let worker = self.translator.as_ref().map(Translator::status);
        match worker {
            Some(aurora_translate::Status::Loading) => Status::Loading,
            Some(aurora_translate::Status::Ready) => Status::Ready,
            Some(aurora_translate::Status::Error(why)) => Status::Error(why),
            Some(aurora_translate::Status::Idle) => Status::NotLoaded,
            _ if !self.model_exists(model) => Status::MissingFile,
            _ if eff.incoming => Status::NotLoaded,
            _ => Status::Off,
        }
    }

    /// The same model file picked again in Preferences: a load that failed
    /// is tried again with the next line (`Translator::retry`), and the file
    /// is looked for anew.
    pub fn retry_model(&mut self) {
        self.file_check = None;
        if let Some(t) = &self.translator {
            t.retry();
        }
    }

    /// Whether the model file is there, asked again at most once a second.
    fn model_exists(&mut self, path: &std::path::Path) -> bool {
        match &self.file_check {
            Some((p, at, there)) if p == path && at.elapsed() < Duration::from_secs(1) => *there,
            _ => {
                let there = path.is_file();
                self.file_check = Some((path.to_path_buf(), Instant::now(), there));
                there
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::transcripts::LineClock;

    fn line(kind: ChatKind, text: &str) -> ChatLine {
        ChatLine {
            time: SystemTime::now(),
            from: "Tess Touch".into(),
            text: text.into(),
            kind,
            source: uuid::Uuid::from_u128(7),
            origin: Origin::Live,
            blocked: false,
            beyond_range: false,
            speaker: Default::default(),
            private_history: false,
        }
    }

    fn sanitized(mut s: Settings) -> Settings {
        sanitize_settings(&mut s);
        s
    }

    #[test]
    fn the_defaults_are_the_legacy_viewers() {
        let s = Settings::default();
        // TranslateChat = 0, TranslateLanguage = "default"
        assert!(!s.incoming);
        assert_eq!(s.language, "default");
        assert!(s.skip_languages.is_empty());
        assert!(s.outgoing);
        assert_eq!(s.outgoing_language, "en");
        assert!(s.model.is_empty());
        assert!(!s.download_offered, "the card has not been answered");
        assert_eq!(sanitized(s.clone()), s);
    }

    #[test]
    fn unknown_languages_go_back_to_their_default() {
        let s = sanitized(Settings {
            language: "xx".into(),
            skip_languages: vec!["EN_gb".into(), "xx".into(), "en".into(), "pt-BR".into()],
            outgoing_language: "nb".into(),
            ..Settings::default()
        });
        assert_eq!((s.language.as_str(), s.outgoing_language.as_str()), ("default", "en"));
        assert_eq!(s.skip_languages, ["en", "pt"]);
        let s = sanitized(Settings {
            language: "ja".into(),
            outgoing_language: "pt".into(),
            ..Settings::default()
        });
        assert_eq!((s.language.as_str(), s.outgoing_language.as_str()), ("ja", "pt"));
    }

    #[test]
    fn the_default_target_is_the_interface_language() {
        assert_eq!(target("default", "de"), Language::German);
        assert_eq!(target("", "fr"), Language::French);
        assert_eq!(target("default", "pt"), Language::Portuguese);
        // an interface language outside the 16
        assert_eq!(target("default", "nb"), Language::English);
        assert_eq!(target("ja", "de"), Language::Japanese);
    }

    #[test]
    fn the_runs_variables_lie_over_the_settings() {
        let s = Settings {
            model: "C:/models/a.gguf".into(),
            outgoing: false,
            skip_languages: vec!["en".into(), "de".into(), "fr".into(), "de".into()],
            ..Settings::default()
        };
        let plain = effective(&s, false, &Env::default(), "en");
        assert!(!plain.incoming && !plain.outgoing && !plain.model_from_env);
        assert_eq!(plain.skip_languages, [Language::German, Language::French]);
        assert_eq!(plain.model, Some(PathBuf::from("C:/models/a.gguf")));
        let env = Env {
            model: Some("D:/b.gguf".into()),
            demo: Some("1".into()),
            ..Env::default()
        };
        let demo = effective(&s, true, &env, "en");
        assert!(demo.incoming && demo.outgoing && demo.model_from_env);
        assert_eq!(demo.model, Some(PathBuf::from("D:/b.gguf")));
        // the demo's variable does nothing outside the demo
        let outside = effective(&s, false, &env, "en");
        assert!(!outside.incoming && !outside.outgoing);
        assert_eq!(effective(&Settings::default(), false, &Env::default(), "en").model, None);
    }

    #[test]
    fn residents_objects_and_ims_are_translated_never_ours_nor_notices() {
        let target = Language::English;
        let text = "Hola, ¿me puedes mandar un tp?";
        assert_eq!(skip(&line(ChatKind::Local(ChatType::Normal), text), target, &[]), None);
        assert_eq!(skip(&line(ChatKind::Local(ChatType::Shout), text), target, &[]), None);
        assert_eq!(skip(&line(ChatKind::Object(ChatType::Normal), text), target, &[]), None);
        assert_eq!(skip(&line(ChatKind::Object(ChatType::OwnerSay), text), target, &[]), None);
        assert_eq!(skip(&line(ChatKind::Im, text), target, &[]), None);
        assert_eq!(skip(&line(ChatKind::Own(ChatType::Normal), text), target, &[]), Some(Skip::Own));
        assert_eq!(skip(&line(ChatKind::System, text), target, &[]), Some(Skip::Notice));
        assert_eq!(skip(&line(ChatKind::Invite(1), text), target, &[]), Some(Skip::Notice));
        assert_eq!(skip(&line(ChatKind::ObjectIm, text), target, &[]), Some(Skip::ObjectIm));
        assert_eq!(
            skip(&line(ChatKind::Object(ChatType::Debug), text), target, &[]),
            Some(Skip::ScriptError)
        );
        let mut history = line(ChatKind::Im, text);
        history.origin = Origin::Log;
        assert_eq!(skip(&history, target, &[]), Some(Skip::History));
        let mut blocked = line(ChatKind::Local(ChatType::Normal), text);
        blocked.blocked = true;
        assert_eq!(skip(&blocked, target, &[]), Some(Skip::Blocked));
    }

    #[test]
    fn lines_without_words_or_in_the_target_are_left() {
        let im = |t| line(ChatKind::Im, t);
        assert_eq!(skip(&im("😀 :) 123"), Language::English, &[]), Some(Skip::Empty));
        assert_eq!(skip(&im(":-P"), Language::English, &[]), Some(Skip::Empty));
        assert_eq!(skip(&im("hahaha"), Language::English, &[]), Some(Skip::Empty));
        assert_eq!(skip(&im("lol :D"), Language::English, &[]), Some(Skip::Empty));
        assert_eq!(skip(&im("/me "), Language::English, &[]), Some(Skip::Empty));
        let german = "Also ich hab heute den ganzen Nachmittag damit verbracht, mein neues Haus auf der Parzelle aufzubauen.";
        assert_eq!(skip(&im(german), Language::German, &[]), Some(Skip::InTarget));
        assert_eq!(skip(&im(german), Language::English, &[]), None);
        assert_eq!(
            skip(&im(german), Language::English, &[Language::German]),
            Some(Skip::IgnoredLanguage)
        );
        assert_eq!(skip(&im(german), Language::English, &[Language::French]), None);
        assert_eq!(
            skip_with_mode(&im(german), Language::German, &[Language::German], ConversationMode::Always, None),
            None
        );
        assert_eq!(
            skip_with_mode(&im("Hola"), Language::English, &[], ConversationMode::Never, None),
            Some(Skip::IgnoredLanguage)
        );
    }

    #[test]
    fn a_short_line_is_in_its_writers_language_unless_it_says_another() {
        let skip = |text, known| skip_with_mode(&line(ChatKind::Im, text), Language::German, &[], ConversationMode::Default, known);
        let short = "jo bin gleich wieder da";
        assert_eq!(skip(short, None), None, "too short to be sure of");
        assert_eq!(skip(short, Some(Language::German)), Some(Skip::InTarget));
        assert_eq!(skip(short, Some(Language::French)), None);
        // loan words that pass for English
        assert_eq!(skip("speedlights kicken", None), None);
        assert_eq!(skip("speedlights kicken", Some(Language::German)), Some(Skip::InTarget));
        // the same person in another language is translated
        assert_eq!(skip("me mandas un tp porfa", Some(Language::German)), None);
    }

    #[test]
    fn a_japanese_writers_kanji_are_not_skipped_as_chinese() {
        let skip = |ignored, known| {
            skip_with_mode(
                &line(ChatKind::Im, "了解"),
                Language::German,
                &[ignored],
                ConversationMode::Default,
                known,
            )
        };
        let japanese = Some(Language::Japanese);
        assert_eq!(skip(Language::Chinese, None), Some(Skip::IgnoredLanguage));
        assert_eq!(skip(Language::Chinese, japanese), None);
        assert_eq!(skip(Language::Japanese, japanese), Some(Skip::IgnoredLanguage));
    }

    /// Residents are heard once each line, whoever they are: not ours, not
    /// objects, not an earlier session's lines; a change of the numbering
    /// repeats nothing.
    #[test]
    fn residents_languages_are_learned_from_their_lines() {
        let mut world = World::new(std::sync::Arc::new(crate::scene::avatar::AvatarLibrary::load()));
        let mut service = Service::default();
        service.heard.start(SystemTime::now() - Duration::from_secs(60));
        let (ana, object) = (uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2));
        let mut said = |kind, source, text: &str| {
            let mut l = line(kind, text);
            l.source = source;
            world.chat.push_back(l);
            world.chat_clock.pushed_back();
        };
        for text in [
            "okay werde mir die mal anschauen",
            "jo bin gleich wieder da",
            "kannst du mir mal nen tp schicken",
            "wer kommt mit zur party?",
        ] {
            said(ChatKind::Local(ChatType::Normal), ana, text);
            said(ChatKind::Object(ChatType::Normal), object, text);
        }
        let mut spoken = Spoken::new();
        service.hear(&world, &mut spoken, false);
        assert_eq!(spoken[&None], [ana]);
        let learned = |s: &Service, id| s.learned.as_ref().and_then(|l| l.language(None, id));
        assert_eq!(learned(&service, ana), Some(Language::German));
        assert_eq!(learned(&service, object), None);
        assert_eq!(service.speakers.len(), 1);
        // the model's word is taken only for the question asked
        service.question = Some((5, (None, ana)));
        service.language_named(4, &Outcome::Named(Some(Named::Ours(Language::French))));
        assert_eq!(service.question, Some((5, (None, ana))));
        service.language_named(5, &Outcome::Named(None));
        assert!(service.names_nothing && service.question.is_none());
        assert_eq!(learned(&service, ana), Some(Language::German));
    }

    /// Someone who writes English nearby and German in private has each
    /// language where they use it.
    #[test]
    fn a_resident_has_a_language_in_each_conversation() {
        let mut world = World::new(std::sync::Arc::new(crate::scene::avatar::AvatarLibrary::load()));
        let mut service = Service::default();
        service.heard.start(SystemTime::now() - Duration::from_secs(60));
        let ana = uuid::Uuid::from_u128(1);
        for text in [
            "where did you get that dress",
            "i have to go now, see you all tomorrow",
            "can you send me a tp please",
        ] {
            let mut l = line(ChatKind::Local(ChatType::Normal), text);
            l.source = ana;
            world.chat.push_back(l);
            world.chat_clock.pushed_back();
        }
        service.hear(&world, &mut Spoken::new(), false);
        let known = |s: &Service, c| s.learned.as_ref().and_then(|l| l.languages().of_resident(c, ana));
        assert_eq!(known(&service, None), Some(Language::English));
        assert_eq!(known(&service, Some(ana)), Some(Language::English), "until heard there");
        let im = world.social.session_mut(ana);
        for text in ["oh sorry wollte nicht stoeren", "war grad bei dir :) wollte deinen paul ansehen"] {
            let mut l = line(ChatKind::Im, text);
            l.source = ana;
            im.lines.push_back(l);
            im.clock.pushed_back();
        }
        service.hear(&world, &mut Spoken::new(), false);
        assert_eq!(known(&service, Some(ana)), Some(Language::German));
        assert_eq!(known(&service, None), Some(Language::English));
    }

    #[test]
    fn conversation_rules_sanitize_and_apply_peer_language() {
        let id_keep = uuid::Uuid::from_u128(1);
        let id_drop = uuid::Uuid::from_u128(2);
        let s = sanitized(Settings {
            conversations: HashMap::from([
                (
                    id_keep,
                    ConversationRule {
                        mode: ConversationMode::Always,
                        peer_language: Some("ES_es".into()),
                    },
                ),
                (
                    id_drop,
                    ConversationRule {
                        mode: ConversationMode::Default,
                        peer_language: Some("xx".into()),
                    },
                ),
            ]),
            ..Settings::default()
        });
        assert_eq!(s.conversations.len(), 1);
        assert_eq!(s.conversations[&id_keep].peer_language.as_deref(), Some("es"));
        let eff = effective(&s, false, &Env::default(), "en");
        assert_eq!(eff.conversations[&id_keep].mode, ConversationMode::Always);
        assert_eq!(eff.conversations[&id_keep].peer_language, Some(Language::Spanish));
    }

    #[test]
    fn a_model_is_offered_only_when_translation_is_used_without_one() {
        let never = || -> bool { panic!("the disk is not read") };
        // used, no model set, or one whose file is not there
        assert!(needs_model(true, false, false, never));
        assert!(needs_model(true, false, true, || false));
        assert!(!needs_model(true, false, true, || true));
        // not used: nothing offered, the disk not read
        assert!(!needs_model(false, false, false, never));
        assert!(!needs_model(false, false, true, never));
        // the run's own model (AURORA_TRANSLATE_MODEL)
        assert!(!needs_model(true, true, true, never));
    }

    #[test]
    fn each_line_is_read_once_from_the_start_of_the_scan() {
        let mut scan = Scan::default();
        let mut lines = VecDeque::new();
        let mut clock = LineClock::default();
        let mut old = line(ChatKind::Im, "before");
        old.time = SystemTime::now() - Duration::from_secs(60);
        lines.push_back(old);
        clock.pushed_back();
        // not running: nothing
        assert_eq!(scan.take(None, &lines, clock).count(), 0);
        scan.start(SystemTime::now() - Duration::from_secs(1));
        // the line older than the start is left
        assert_eq!(scan.take(None, &lines, clock).count(), 0);
        lines.push_back(line(ChatKind::Im, "one"));
        lines.push_back(line(ChatKind::Im, "two"));
        clock.pushed_back();
        let texts: Vec<_> = scan.take(None, &lines, clock).map(|l| l.text.clone()).collect();
        assert_eq!(texts, ["one", "two"]);
        assert_eq!(scan.take(None, &lines, clock).count(), 0, "read once");
        // the bound drops the oldest line: the numbers follow
        lines.pop_front();
        clock.popped_front();
        lines.push_back(line(ChatKind::Im, "three"));
        clock.pushed_back();
        let texts: Vec<_> = scan.take(None, &lines, clock).map(|l| l.text.clone()).collect();
        assert_eq!(texts, ["three"]);
        // renumbered: read again from the start (the keys tell what was asked)
        clock.renumbered();
        assert_eq!(scan.take(None, &lines, clock).count(), 3);
        // a new conversation: all its lines since the start
        assert_eq!(scan.take(Some(uuid::Uuid::from_u128(1)), &lines, clock).count(), 3);
        scan.stop();
        assert_eq!(scan.take(None, &lines, clock).count(), 0);
    }

    /// Picking the same file again looks for it at once, instead of
    /// answering from the last second's look.
    #[test]
    fn picking_the_model_again_looks_for_the_file_anew() {
        let dir = std::env::temp_dir().join(format!("aurora-translate-pick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test folder");
        let model = dir.join("model.gguf");
        std::fs::remove_file(&model).ok();
        let mut service = Service::default();
        assert!(!service.model_exists(&model));
        std::fs::write(&model, b"weights").expect("test file");
        assert!(!service.model_exists(&model), "asked again within the second");
        service.retry_model();
        assert!(service.model_exists(&model));
        std::fs::remove_dir_all(&dir).ok();
    }
}
