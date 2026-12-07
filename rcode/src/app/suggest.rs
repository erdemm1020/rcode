//! Suggestions from a model, shown after the cursor.
use super::{App, Focus, Message};
use crate::ai::{self, Backend, Job, Reply, Suggester};
use crate::vim::Mode;
use crate::workspace::DocId;
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Where a suggestion belongs: it is only good for this text and cursor.
#[derive(Clone, PartialEq)]
struct Spot {
    doc: DocId,
    revision: u64,
    cursor: usize,
}

#[derive(Default)]
pub(super) struct Ai {
    worker: Suggester,
    backend: Option<Backend>,
    /// Ticket of the request still wanted.
    awaited: Option<u64>,
    /// Where the request in flight, or the last answered one, was made.
    asked: Option<Spot>,
    ghost: Option<(Spot, String)>,
    /// The last failure shown, so that it is not repeated at every pause.
    error: Option<String>,
}

impl App {
    /// Chooses who answers; without it no suggestion is ever asked.
    pub fn set_ai_backend(&mut self, backend: Backend) {
        self.ai.backend = Some(backend);
    }

    pub(super) fn start_ai(&mut self, messages: Sender<Message>) {
        if let Some(backend) = self.ai.backend.take() {
            self.ai.worker.start(backend, move |reply| {
                // Fails only while quitting.
                let _ = messages.send(Message::Ai(reply));
            });
        }
    }

    fn spot(&self) -> Spot {
        let doc = self.doc();
        Spot { doc: self.view().doc, revision: doc.revision(), cursor: doc.cursor() }
    }

    /// The text suggested for the cursor where it is now.
    pub fn suggestion(&self) -> Option<&str> {
        let (spot, text) = self.ai.ghost.as_ref()?;
        (*spot == self.spot()).then_some(text.as_str())
    }

    /// True while an answer is expected.
    pub fn suggesting(&self) -> bool {
        self.ai.awaited.is_some()
    }

    pub(super) fn dismiss_suggestion(&mut self) {
        self.ai.ghost = None;
    }

    /// Drops the request under way, as when the settings change.
    pub(super) fn forget_suggestions(&mut self) {
        self.ai.worker.cancel();
        (self.ai.awaited, self.ai.asked, self.ai.error) = (None, None, None);
    }

    /// Called after every event: forgets a suggestion that no longer fits, and
    /// asks for a new one when typing has changed the text.
    pub(super) fn suggest_after(&mut self, before: (DocId, u64), typing: bool) {
        let spot = self.spot();
        if self.ai.ghost.as_ref().is_some_and(|g| g.0 != spot) {
            self.ai.ghost = None;
        }
        if !self.ai.worker.available() {
            return;
        }
        if !self.config.ai.enabled {
            return self.forget_suggestions();
        }
        let edited = typing && before.0 == spot.doc && before.1 != spot.revision;
        if !edited || self.ai.asked.as_ref() == Some(&spot) {
            return;
        }
        if self.suggestion_wanted() {
            self.ask_suggestion(spot);
        } else {
            self.forget_suggestions();
        }
    }

    /// Whether a suggestion makes sense here: writing in a file that may be sent,
    /// at the end of a line.
    fn suggestion_wanted(&self) -> bool {
        let doc = self.doc();
        let free = self.palette.is_none() && self.prompt.is_none() && self.popup.is_none();
        let writing =
            !matches!(self.vim_mode(), Some(Mode::Normal | Mode::Visual | Mode::VisualLine));
        let end = doc.line_end(doc.line_of(doc.cursor()));
        let rest_is_blank = doc.rope().slice(doc.cursor()..end).chars().all(char::is_whitespace);
        free && writing
            && self.focus == Focus::Editor
            && !doc.is_read_only()
            && !doc.is_image()
            && doc.title().is_none()
            && doc.selection().is_none()
            && rest_is_blank
            && doc.path().is_none_or(ai::allowed)
    }

    fn ask_suggestion(&mut self, spot: Spot) {
        let doc = self.doc();
        let name = doc
            .path()
            .and_then(|p| p.file_name())
            .map_or_else(|| "sans nom".to_string(), |n| n.to_string_lossy().into_owned());
        let language = self.highlighter.language(spot.doc).unwrap_or("texte").to_string();
        let job = Job {
            rope: doc.rope().clone(),
            cursor: spot.cursor,
            name,
            language,
            model: self.config.ai.model.clone(),
            delay: Duration::from_millis(u64::from(self.config.ai.delay)),
        };
        self.ai.awaited = self.ai.worker.send(job);
        self.ai.asked = self.ai.awaited.map(|_| spot);
    }

    /// Asks now, wherever the cursor is, as the palette command does.
    pub(super) fn suggest_now(&mut self) {
        if !self.config.ai.enabled {
            return self.notify("IA désactivée : voir Réglages, « suggestions en ligne »");
        }
        if !self.ai.worker.available() {
            return self.notify("IA indisponible");
        }
        if !self.doc().path().is_none_or(ai::allowed) {
            return self.notify("IA : ce fichier ne contient sans doute pas de code à envoyer");
        }
        let spot = self.spot();
        self.ai.ghost = None;
        self.ask_suggestion(spot);
    }

    pub(super) fn suggestion_reply(&mut self, reply: Reply) {
        if self.ai.awaited != Some(reply.ticket) {
            return;
        }
        self.ai.awaited = None;
        match reply.result {
            Ok(text) => {
                self.ai.error = None;
                let here = self.ai.asked.clone().filter(|spot| *spot == self.spot());
                if let Some(spot) = here.filter(|_| !text.is_empty()) {
                    self.ai.ghost = Some((spot, text));
                }
            }
            Err(error) => {
                if self.ai.error.as_ref() != Some(&error) {
                    self.notify(&format!("IA : {error}"));
                    self.ai.error = Some(error);
                }
            }
        }
    }

    /// Inserts the suggestion. False when there is none.
    pub(super) fn accept_suggestion(&mut self) -> bool {
        let Some(text) = self.suggestion().map(str::to_string) else { return false };
        self.ai.ghost = None;
        self.workspace.doc_mut().insert_text(&text);
        self.view.follow = true;
        true
    }
}
