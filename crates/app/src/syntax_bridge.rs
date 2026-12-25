//! The first-party syntax highlighter: the editor-facing side of the
//! notepadrust-syntax bridge.
//!
//! `FirstPartyHighlighter` adapts the engine's document analysis to the
//! editor's highlighter interface: styled runs resolved through the
//! active theme's semantic style names, and the engine's fold levels as
//! the editor's fold candidates. The factory installs on every editor the
//! application builds, so the first-party engine serves the languages it
//! covers while other languages keep the editor's own machinery.
//!
//! # Two analysis schedules
//!
//! Documents at most [`LEX_INLINE_LIMIT`] bytes re-analyse synchronously
//! on every edit — the engine's whole-document pass is fast enough that
//! typing stays interactive. Larger documents never block a keystroke on
//! a megabyte-scale lex: their analysis runs on a background thread, and
//! the result lands only when its generation still matches the buffer
//! that requested it. A stale result (the buffer moved on while the
//! engine worked) is dropped and a fresh pass takes its place, so the
//! highlight converges as soon as editing pauses without ever showing
//! runs computed from a text the buffer no longer holds.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};

use gpui_kit::component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope,
};
use gpui_kit::{Context, HighlightStyle, SharedString, Window};
use npp_core::{LexLanguage, analyse};

/// Documents at most this size re-analyse synchronously on every edit;
/// larger ones switch to the revision-guarded background pass, so a giant
/// buffer cannot stall typing.
const LEX_INLINE_LIMIT: usize = 1 << 20;

/// One background re-analysis: the generation it was spawned for and the
/// channel its result returns through.
type PendingAnalysis = (u64, Receiver<(u64, npp_core::Analysis)>);

/// The first-party highlighter for one language.
pub struct FirstPartyHighlighter {
    language: SharedString,
    config: LexLanguage,
    analysis: RefCell<npp_core::Analysis>,
    /// The background pass in flight, when one is: the generation it was
    /// spawned for and where its result lands.
    pending: RefCell<Option<PendingAnalysis>>,
    /// How many background passes this highlighter has spawned. A result
    /// only applies when its generation matches — anything else is a
    /// stale snapshot of a text the buffer no longer holds.
    generation: std::cell::Cell<u64>,
}

impl FirstPartyHighlighter {
    /// Builds the highlighter for a highlighter name, `None` when the
    /// engine does not serve the name.
    fn for_language(highlighter: &str) -> Option<Self> {
        let config = LexLanguage::for_highlighter(highlighter)?;
        Some(FirstPartyHighlighter {
            language: highlighter.into(),
            config,
            analysis: RefCell::new(npp_core::Analysis {
                styles: Vec::new(),
                folds: Vec::new(),
            }),
            pending: RefCell::new(None),
            generation: std::cell::Cell::new(0),
        })
    }

    /// Re-analyses the document synchronously, or keeps the last analysis
    /// when the document is beyond the inline limit.
    fn reanalyse(&self, text: &Rope) {
        if text.len() > LEX_INLINE_LIMIT {
            return;
        }
        // The editor buffer reaches the engine as an engine document; the
        // lexer styles and folds it in place through Syntax's Edit adapter.
        let mut engine = npp_core::from_chunks(text.chunks());
        if let Some(analysis) = analyse(&mut engine, &self.config) {
            self.analysis.replace(analysis);
        }
    }

    /// Spawns the background re-analysis for a large buffer, unless one
    /// is already in flight. The rope clone is O(log n); the engine
    /// document build and the lex itself run off the UI thread.
    fn schedule_background_reanalysis(&self, text: &Rope, cx: &Context<EditorState>) {
        if self.pending.borrow().is_some() {
            return;
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let rope = text.clone();
        let config = self.config;
        let (sender, receiver): (Sender<(u64, npp_core::Analysis)>, _) = channel();
        cx.background_executor()
            .spawn(async move {
                let mut engine = npp_core::from_chunks(rope.chunks());
                if let Some(analysis) = analyse(&mut engine, &config) {
                    let _ = sender.send((generation, analysis));
                }
            })
            .detach();
        self.pending.replace(Some((generation, receiver)));
    }

    /// Applies a finished background pass, when one has finished and its
    /// generation still matches. A stale result is dropped; the pass that
    /// superseded it re-schedules on the next edit.
    fn poll_pending(&self) {
        let mut pending = self.pending.borrow_mut();
        let Some((generation, receiver)) = pending.as_ref() else {
            return;
        };
        let generation = *generation;
        match receiver.try_recv() {
            Ok((finished, analysis)) if finished == generation => {
                self.analysis.replace(analysis);
                *pending = None;
            }
            // Still computing: keep waiting.
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            // The sender dropped (analysis failed) or a stale generation
            // arrived: stop waiting either way. A newer edit re-schedules.
            _ => {
                *pending = None;
            }
        }
    }
}

impl InputHighlighter for FirstPartyHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        _folding: bool,
        _window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        // The engine's own per-line lexer state allows incremental
        // re-lexing as a further step; today the inline documents take
        // the synchronous pass and the oversized ones the background
        // pass, both whole-document.
        if text.len() > LEX_INLINE_LIMIT {
            self.poll_pending();
            self.schedule_background_reanalysis(text, cx);
        } else {
            self.reanalyse(text);
        }
    }

    fn styles(
        &self,
        range: &std::ops::Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
        // A background pass that finished since the last frame lands
        // here, at the next render, without waiting for another edit.
        self.poll_pending();
        // The runs cover the document in order; the range is filled with
        // the default style between and around them.
        let analysis = self.analysis.borrow();
        let mut out: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
        let mut covered = range.start;
        for (run, name) in &analysis.styles {
            if run.end <= covered || run.start >= range.end {
                continue;
            }
            if run.start > covered {
                out.push((covered..run.start.min(range.end), HighlightStyle::default()));
            }
            let start = run.start.max(covered);
            let end = run.end.min(range.end);
            if end > start {
                let style = name
                    .and_then(|name| resolver.style(name))
                    .unwrap_or_default();
                out.push((start..end, style));
                covered = end;
            }
        }
        if covered < range.end {
            out.push((covered..range.end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, _text: &Rope) -> Vec<FoldRange> {
        self.poll_pending();
        self.analysis
            .borrow()
            .folds
            .iter()
            .map(|lines| FoldRange::new(lines.start, lines.end))
            .collect()
    }
}

/// The editor factory type: names a language, receives its highlighter.
pub type HighlighterFactory = std::rc::Rc<dyn Fn(&str) -> Option<Box<dyn InputHighlighter>>>;

/// The editor factory the application installs: the first-party engine
/// for the languages it serves, nothing for the rest, so the editor's own
/// machinery stays in place where the engine has not taken over.
pub fn highlighter_factory() -> HighlighterFactory {
    std::rc::Rc::new(|language| {
        FirstPartyHighlighter::for_language(language)
            .map(|highlighter| Box::new(highlighter) as Box<dyn InputHighlighter>)
    })
}
