//! The first-party syntax highlighter: the editor-facing side of the
//! notepadrust-syntax bridge.
//!
//! `FirstPartyHighlighter` adapts the engine's whole-document analysis to
//! the editor's highlighter interface: styled runs resolved through the
//! active theme's semantic style names, and the engine's fold levels as
//! the editor's fold candidates. The factory installs on every editor the
//! application builds, so the first-party engine serves the languages it
//! covers while other languages keep the editor's own machinery.

use std::ops::Range;

use gpui_kit::component::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope,
};
use gpui_kit::{Context, HighlightStyle, SharedString, Window};
use npp_core::{LexLanguage, analyse};

/// Documents at most this size re-lex on every edit; larger ones keep
/// their last analysis, so a giant buffer cannot stall typing.
const LEX_INLINE_LIMIT: usize = 1 << 20;

/// The first-party highlighter for one language.
pub struct FirstPartyHighlighter {
    language: SharedString,
    config: LexLanguage,
    analysis: npp_core::Analysis,
}

impl FirstPartyHighlighter {
    /// Builds the highlighter for a highlighter name, `None` when the
    /// engine does not serve the name.
    fn for_language(highlighter: &str) -> Option<Self> {
        let config = LexLanguage::for_highlighter(highlighter)?;
        Some(FirstPartyHighlighter {
            language: highlighter.into(),
            config,
            analysis: npp_core::Analysis {
                styles: Vec::new(),
                folds: Vec::new(),
            },
        })
    }

    /// Re-analyses the document, or keeps the last analysis when the
    /// document is beyond the inline limit.
    fn reanalyse(&mut self, text: &Rope) {
        if text.len() > LEX_INLINE_LIMIT {
            return;
        }
        // The editor buffer reaches the engine as an engine document; the
        // lexer styles and folds it in place through Syntax's Edit adapter.
        let mut engine = npp_core::from_chunks(text.chunks());
        if let Some(analysis) = analyse(&mut engine, &self.config) {
            self.analysis = analysis;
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
        _cx: &mut Context<EditorState>,
    ) {
        // The whole-document pass is the first step: the engine's own
        // per-line lexer state allows incremental re-lexing as the next
        // step of the integration.
        self.reanalyse(text);
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        // The runs cover the document in order; the range is filled with
        // the default style between and around them.
        let mut out: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
        let mut covered = range.start;
        for (run, name) in &self.analysis.styles {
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
        self.analysis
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
