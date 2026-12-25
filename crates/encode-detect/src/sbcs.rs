//! Single-byte charset detection: the sequence-model prober, the Hebrew
//! logical/visual prober, and the group that runs every model (ports of
//! `nsSBCharSetProber`, `nsHebrewProber`, `nsSBCSGroupProber`).

use crate::candbuf::FixedBuf;
use crate::modern::Method;
use crate::prober::{Candidate, ProbingState, filter_without_english_letters_into};
use alloc::vec::Vec;

// Special orders in the generated charToOrderMap tables.
const ILL: u8 = 255;
const CTR: u8 = 254;
const SYMBOL_CAT_ORDER: u8 = 250;
const SB_ENOUGH_REL_THRESHOLD: u32 = 1024;
const POSITIVE_SHORTCUT_THRESHOLD: f32 = 0.95;
const NEGATIVE_SHORTCUT_THRESHOLD: f32 = 0.05;
const NUMBER_OF_SEQ_CAT: usize = 4;
const POSITIVE_CAT: usize = NUMBER_OF_SEQ_CAT - 1;
const PROBABLE_CAT: usize = NUMBER_OF_SEQ_CAT - 2;
const NEGATIVE_CAT: usize = 0;

/// A generated single-byte charset model (upstream `SequenceModel`).
pub struct SequenceModel {
    /// 256-entry byte → character order map.
    pub char_to_order_map: &'static [u8; 256],
    /// `freq_char_count²` precedence matrix for two-character sequences.
    pub precedence_matrix: &'static [u8],
    pub freq_char_count: usize,
    /// Typical ratio of positive sequences in native text.
    pub typical_positive_ratio: f32,
    /// Whether the script keeps English letters (unimplemented upstream;
    /// always false in current models).
    #[allow(dead_code)]
    pub keep_english_letter: bool,
    pub charset_name: &'static str,
    pub lang_name: &'static str,
}

/// The single-byte charset prober.
pub(crate) struct SingleByteCharSetProber {
    model: &'static SequenceModel,
    reversed: bool,
    state: ProbingState,
    last_order: u8,
    total_seqs: u32,
    seq_counters: [u32; NUMBER_OF_SEQ_CAT],
    total_char: u32,
    ctrl_char: u32,
    freq_char: u32,
    out_char: u32,
    /// Optional auxiliary prober deciding the reported name (Hebrew
    /// logical/visual).
    name_prober: Option<usize>, // index into the group's prober list
}

impl SingleByteCharSetProber {
    pub(crate) fn new(model: &'static SequenceModel) -> Self {
        Self::with_options(model, false, None)
    }

    pub(crate) fn with_options(
        model: &'static SequenceModel,
        reversed: bool,
        name_prober: Option<usize>,
    ) -> Self {
        SingleByteCharSetProber {
            model,
            reversed,
            state: ProbingState::Detecting,
            last_order: 255,
            total_seqs: 0,
            seq_counters: [0; NUMBER_OF_SEQ_CAT],
            total_char: 0,
            ctrl_char: 0,
            freq_char: 0,
            out_char: 0,
            name_prober,
        }
    }

    pub(crate) fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        // Phase-6 survivor-scan cost: the model's tables are loop
        // invariants — hoist them into locals, and look the byte
        // orders up eight at a time so the table loads pipeline ahead
        // of the per-byte update chain. The update arithmetic per byte
        // (and therefore every counter and confidence) is the exact
        // reference sequence: batching the *lookups* cannot change an
        // observable value, so compat answers stay bit-exact.
        let map = self.model.char_to_order_map;
        let fcc = self.model.freq_char_count;
        let matrix = self.model.precedence_matrix;
        let reversed = self.reversed;

        // One byte's update, shared by the unrolled batches and the
        // tail loop. The exit label (`'outer`: an illegal byte ends the
        // prober) is passed in as a lifetime token — labels do not
        // cross macro hygiene boundaries.
        macro_rules! update {
            ($label:lifetime, $order:expr) => {{
                let order = $order;
                self.total_char += 1;
                if order == ILL {
                    // Illegal codepoint: this prober is out.
                    self.state = ProbingState::NotMe;
                    break $label;
                } else if order == CTR {
                    self.ctrl_char += 1;
                } else if (order as usize) < fcc {
                    self.freq_char += 1;

                    if (self.last_order as usize) < fcc {
                        self.total_seqs += 1;
                        // The matrix is `fcc²` long and both factors are
                        // `< fcc` here, so the index is in range by
                        // construction.
                        let idx = if !reversed {
                            self.last_order as usize * fcc + order as usize
                        } else {
                            order as usize * fcc + self.last_order as usize
                        };
                        self.seq_counters[matrix[idx] as usize] += 1;
                    } else if self.last_order < SYMBOL_CAT_ORDER {
                        self.seq_counters[NEGATIVE_CAT] += 1;
                        self.total_seqs += 1;
                    }
                } else if order < SYMBOL_CAT_ORDER {
                    self.out_char += 1;

                    if self.last_order < SYMBOL_CAT_ORDER {
                        self.total_seqs += 1;
                        self.seq_counters[NEGATIVE_CAT] += 1;
                    }
                }
                self.last_order = order;
            }};
        }

        // A labeled block scopes the exit label over both paths: the
        // plain per-byte loop for small buffers, the batched scan for
        // everything else (batch loop plus a short tail).
        'outer: {
            // Small buffers (word-sized filtered segments, byte-at-a-time
            // feeds) keep the plain per-byte loop: the unrolled batch's
            // extra code costs more than the batched loads save below a
            // couple of dozen bytes.
            if buf.len() < 32 {
                for &b in buf {
                    update!('outer, map[b as usize]);
                }
            } else {
                let mut pos = 0usize;
                while pos + 4 <= buf.len() {
                    let b = &buf[pos..pos + 4];
                    // The four order lookups, batched so the loads issue
                    // together ahead of the update chain.
                    let o0 = map[b[0] as usize];
                    let o1 = map[b[1] as usize];
                    let o2 = map[b[2] as usize];
                    let o3 = map[b[3] as usize];
                    update!('outer, o0);
                    update!('outer, o1);
                    update!('outer, o2);
                    update!('outer, o3);
                    pos += 4;
                }
                for &b in &buf[pos..] {
                    update!('outer, map[b as usize]);
                }
            }
        }

        if self.state == ProbingState::Detecting && self.total_seqs > SB_ENOUGH_REL_THRESHOLD {
            let cf = self.confidence();
            if cf > POSITIVE_SHORTCUT_THRESHOLD {
                self.state = ProbingState::FoundIt;
            } else if cf < NEGATIVE_SHORTCUT_THRESHOLD {
                self.state = ProbingState::NotMe;
            }
        }
        self.state
    }

    #[allow(dead_code)]
    pub(crate) fn state(&self) -> ProbingState {
        self.state
    }

    pub(crate) fn reset(&mut self) {
        self.state = ProbingState::Detecting;
        self.last_order = 255;
        self.seq_counters = [0; NUMBER_OF_SEQ_CAT];
        self.total_seqs = 0;
        self.total_char = 0;
        self.ctrl_char = 0;
        self.freq_char = 0;
        self.out_char = 0;
    }

    pub(crate) fn confidence(&self) -> f32 {
        if self.total_seqs > 0 {
            let positive_seqs = self.seq_counters[POSITIVE_CAT] as f32;
            let probable_seqs = self.seq_counters[PROBABLE_CAT] as f32;
            let negative_seqs = self.seq_counters[NEGATIVE_CAT] as f32;

            let mut r = (positive_seqs + probable_seqs / 4.0 - negative_seqs * 4.0)
                / self.total_seqs as f32
                / self.model.typical_positive_ratio;
            r = r * (self.total_char - self.out_char - self.ctrl_char) as f32
                / self.total_char as f32;
            r = r * self.freq_char as f32 / self.total_char as f32;
            r
        } else {
            0.01
        }
    }

    /// The encoding this prober reports; resolved through the name prober
    /// when one is attached (Hebrew).
    pub(crate) fn charset_name(&self) -> &'static str {
        self.model.charset_name
    }

    pub(crate) fn language(&self) -> &'static str {
        self.model.lang_name
    }

    pub(crate) fn name_prober_index(&self) -> Option<usize> {
        self.name_prober
    }
}

// -------------------------------------------------------------- Hebrew ----

const MIN_FINAL_CHAR_DISTANCE: i32 = 5;
const MIN_MODEL_DISTANCE: f32 = 0.01;
const VISUAL_HEBREW_NAME: &str = "ISO-8859-8";
const LOGICAL_HEBREW_NAME: &str = "WINDOWS-1255";

// windows-1255 / ISO-8859-8 code points of interest.
const FINAL_KAF: u8 = 0xEA;
const NORMAL_KAF: u8 = 0xEB;
const FINAL_MEM: u8 = 0xED;
const NORMAL_MEM: u8 = 0xEE;
const FINAL_NUN: u8 = 0xEF;
const NORMAL_NUN: u8 = 0xF0;
const FINAL_PE: u8 = 0xF3;
const NORMAL_PE: u8 = 0xF4;
const FINAL_TSADI: u8 = 0xF5;
#[allow(dead_code)]
const NORMAL_TSADI: u8 = 0xF6;

fn is_final(c: u8) -> bool {
    c == FINAL_KAF || c == FINAL_MEM || c == FINAL_NUN || c == FINAL_PE || c == FINAL_TSADI
}

fn is_non_final(c: u8) -> bool {
    // The normal Tsadi is not a good Non-Final letter (see upstream
    // comment about apostrophes after tsadi).
    c == NORMAL_KAF || c == NORMAL_MEM || c == NORMAL_NUN || c == NORMAL_PE
}

/// Final-letter analysis deciding logical vs visual Hebrew order. Sits in
/// the SBCS group between the logical and visual windows-1255 probers.
///
/// The `logical_prob`/`visual_prob` indices point at the two windows-1255
/// model probers inside the owning group.
pub(crate) struct HebrewProber {
    final_char_logical_score: i32,
    final_char_visual_score: i32,
    prev: u8,
    before_prev: u8,
    /// Group-level index of the logical windows-1255 prober.
    logical_prob: usize,
    /// Group-level index of the visual (reversed) windows-1255 prober.
    visual_prob: usize,
}

impl HebrewProber {
    pub(crate) fn new(logical_prob: usize, visual_prob: usize) -> Self {
        HebrewProber {
            final_char_logical_score: 0,
            final_char_visual_score: 0,
            prev: b' ',
            before_prev: b' ',
            logical_prob,
            visual_prob,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.final_char_logical_score = 0;
        self.final_char_visual_score = 0;
        // Simulate a word delimiter at the start of the data.
        self.prev = b' ';
        self.before_prev = b' ';
    }

    pub(crate) fn handle_data(
        &mut self,
        buf: &[u8],
        logical_state: ProbingState,
        visual_state: ProbingState,
    ) -> ProbingState {
        // Both model probers said "not me" — no reason to continue.
        if logical_state == ProbingState::NotMe && visual_state == ProbingState::NotMe {
            return ProbingState::NotMe;
        }
        for &cur in buf {
            if cur == b' ' {
                // A word just ended.
                if self.before_prev != b' ' {
                    if is_final(self.prev) {
                        // [-2 not space][-1 final letter][space]: logical.
                        self.final_char_logical_score += 1;
                    } else if is_non_final(self.prev) {
                        // [-2 not space][-1 non-final letter][space]: visual.
                        self.final_char_visual_score += 1;
                    }
                }
            } else if self.before_prev == b' ' && is_final(self.prev) && cur != b' ' {
                // [space][-1 final letter][not space]: visual.
                self.final_char_visual_score += 1;
            }
            self.before_prev = self.prev;
            self.prev = cur;
        }
        ProbingState::Detecting
    }

    /// Decide the encoding name from final-letter scores and the model
    /// confidences of the logical/visual probers.
    pub(crate) fn charset_name(
        &self,
        logical_confidence: f32,
        visual_confidence: f32,
    ) -> &'static str {
        let finalsub = self.final_char_logical_score - self.final_char_visual_score;
        if finalsub >= MIN_FINAL_CHAR_DISTANCE {
            return LOGICAL_HEBREW_NAME;
        }
        if finalsub <= -MIN_FINAL_CHAR_DISTANCE {
            return VISUAL_HEBREW_NAME;
        }

        let modelsub = logical_confidence - visual_confidence;
        if modelsub > MIN_MODEL_DISTANCE {
            return LOGICAL_HEBREW_NAME;
        }
        if modelsub < -MIN_MODEL_DISTANCE {
            return VISUAL_HEBREW_NAME;
        }

        if finalsub < 0 {
            return VISUAL_HEBREW_NAME;
        }
        LOGICAL_HEBREW_NAME
    }

    pub(crate) fn language(&self) -> &'static str {
        "he"
    }
}

// --------------------------------------------------------------- group ----

use crate::data::lang_models::*;

/// Which prober occupies a slot in the SBCS group.
enum GroupEntry {
    Model(SingleByteCharSetProber),
    Hebrew(HebrewProber),
}

/// The single-byte group prober: 122 entries over 120 sequence models.
pub(crate) struct SbcsGroupProber {
    entries: Vec<GroupEntry>,
    is_active: Vec<bool>,
    /// The construction-time activity mask (the hint filter resolved
    /// per entry): `reset` restores it, so denied entries stay denied
    /// across reuse. All-true for an unfiltered (compat) group.
    initial_active: Vec<bool>,
    best_guess: isize,
    state: ProbingState,
    /// Reused filter scratch so feeding does not allocate.
    filter_buf: Vec<u8>,
    /// Reused ranking scratch for the modern candidate list (cleared
    /// per call, capacity retained — no allocation in the steady
    /// state).
    rows_buf: Vec<(usize, f32, &'static str, &'static str)>,
}

macro_rules! model {
    ($m:expr) => {
        GroupEntry::Model(SingleByteCharSetProber::new($m))
    };
}

impl SbcsGroupProber {
    /// The unfiltered construction (compat default: every encoding
    /// allowed — equivalent to `new_filtered` with the all-true mask).
    /// Production paths always pass an explicit mask; the unfiltered
    /// form is the test/oracle baseline.
    #[cfg(test)]
    pub(crate) fn new() -> Self {
        SbcsGroupProber::new_filtered(&[true; crate::encoding::N_ENCODINGS], false)
    }

    /// Constructs the group with the hint filter resolved per entry:
    /// a model whose charset the mask denies starts inactive and never
    /// sees a byte — the prober-construction-level enforcement that
    /// also speeds filtered scans. With the default all-true mask this
    /// is exactly the unfiltered construction.
    ///
    /// The Hebrew cluster (the final-letter prober and its windows-1255
    /// model pair) runs when *either* of its two possible answers
    /// (WINDOWS-1255 logical, ISO-8859-8 visual) is allowed — the
    /// name is decided by content at finish time, and the answer-level
    /// filter then drops a landing-on-denied name.
    ///
    /// `full_breadth` appends the six Phase-4 first-party models
    /// (KOI8-U Ukrainian, windows-874 Thai, ISO-8859-14 Welsh and the
    /// mac-roman French/German/Italian models) after the reference's
    /// 122 entries: the reference order — and therefore compat's
    /// equal-confidence tie order — is untouched. Modern mode always
    /// runs them; compat only in `full-breadth` feature builds.
    pub(crate) fn new_filtered(
        allowed: &[bool; crate::encoding::N_ENCODINGS],
        full_breadth: bool,
    ) -> Self {
        let allows_name = |name: &str| {
            crate::Encoding::from_name(name)
                .map(|e| allowed[e as usize])
                .unwrap_or(true)
        };
        let mut entries: Vec<GroupEntry> = Vec::with_capacity(if full_breadth { 128 } else { 122 });

        // Prober order is upstream's `nsSBCSGroupProber` constructor order
        // exactly; the fallback best guess is entry 0 (windows-1251
        // Russian), matching upstream's "use default" quirk.
        entries.push(model!(&WINDOWS_1251_RUSSIAN_MODEL));
        entries.push(model!(&KOI8_R_RUSSIAN_MODEL));
        entries.push(model!(&ISO_8859_5_RUSSIAN_MODEL));
        entries.push(model!(&MAC_CYRILLIC_RUSSIAN_MODEL));
        entries.push(model!(&IBM866_RUSSIAN_MODEL));
        entries.push(model!(&IBM855_RUSSIAN_MODEL));

        entries.push(model!(&ISO_8859_7_GREEK_MODEL));
        entries.push(model!(&WINDOWS_1253_GREEK_MODEL));
        entries.push(model!(&CP737_GREEK_MODEL));

        entries.push(model!(&ISO_8859_5_BULGARIAN_MODEL));
        entries.push(model!(&WINDOWS_1251_BULGARIAN_MODEL));

        // Hebrew: the final-letter prober plus the windows-1255 model in
        // logical (normal) and visual (reversed) modes, then IBM-862 in
        // logical and visual modes.
        let heb_idx = entries.len();
        entries.push(GroupEntry::Hebrew(HebrewProber::new(
            heb_idx + 1,
            heb_idx + 2,
        )));
        entries.push(GroupEntry::Model(SingleByteCharSetProber::with_options(
            &WINDOWS_1255_HEBREW_MODEL,
            false,
            Some(heb_idx),
        )));
        entries.push(GroupEntry::Model(SingleByteCharSetProber::with_options(
            &WINDOWS_1255_HEBREW_MODEL,
            true,
            Some(heb_idx),
        )));
        entries.push(GroupEntry::Model(SingleByteCharSetProber::with_options(
            &IBM862_HEBREW_MODEL,
            false,
            None,
        )));
        entries.push(GroupEntry::Model(SingleByteCharSetProber::with_options(
            &IBM862_HEBREW_MODEL,
            true,
            None,
        )));

        entries.push(model!(&TIS_620_THAI_MODEL));
        entries.push(model!(&ISO_8859_11_THAI_MODEL));

        entries.push(model!(&ISO_8859_1_FRENCH_MODEL));
        entries.push(model!(&ISO_8859_15_FRENCH_MODEL));
        entries.push(model!(&WINDOWS_1252_FRENCH_MODEL));

        entries.push(model!(&ISO_8859_1_SPANISH_MODEL));
        entries.push(model!(&ISO_8859_15_SPANISH_MODEL));
        entries.push(model!(&WINDOWS_1252_SPANISH_MODEL));

        entries.push(model!(&ISO_8859_2_HUNGARIAN_MODEL));
        entries.push(model!(&WINDOWS_1250_HUNGARIAN_MODEL));

        entries.push(model!(&ISO_8859_1_GERMAN_MODEL));
        entries.push(model!(&WINDOWS_1252_GERMAN_MODEL));

        entries.push(model!(&ISO_8859_3_ESPERANTO_MODEL));

        entries.push(model!(&ISO_8859_3_TURKISH_MODEL));
        entries.push(model!(&ISO_8859_9_TURKISH_MODEL));

        entries.push(model!(&ISO_8859_6_ARABIC_MODEL));
        entries.push(model!(&WINDOWS_1256_ARABIC_MODEL));

        entries.push(model!(&VISCII_VIETNAMESE_MODEL));
        entries.push(model!(&WINDOWS_1258_VIETNAMESE_MODEL));

        entries.push(model!(&ISO_8859_15_DANISH_MODEL));
        entries.push(model!(&ISO_8859_1_DANISH_MODEL));
        entries.push(model!(&WINDOWS_1252_DANISH_MODEL));
        entries.push(model!(&IBM865_DANISH_MODEL));

        entries.push(model!(&ISO_8859_13_LITHUANIAN_MODEL));
        entries.push(model!(&ISO_8859_10_LITHUANIAN_MODEL));
        entries.push(model!(&ISO_8859_4_LITHUANIAN_MODEL));

        entries.push(model!(&ISO_8859_13_LATVIAN_MODEL));
        entries.push(model!(&ISO_8859_10_LATVIAN_MODEL));
        entries.push(model!(&ISO_8859_4_LATVIAN_MODEL));

        entries.push(model!(&ISO_8859_1_PORTUGUESE_MODEL));
        entries.push(model!(&ISO_8859_9_PORTUGUESE_MODEL));
        entries.push(model!(&ISO_8859_15_PORTUGUESE_MODEL));
        entries.push(model!(&WINDOWS_1252_PORTUGUESE_MODEL));

        entries.push(model!(&ISO_8859_3_MALTESE_MODEL));

        entries.push(model!(&WINDOWS_1250_CZECH_MODEL));
        entries.push(model!(&ISO_8859_2_CZECH_MODEL));
        entries.push(model!(&MAC_CENTRALEUROPE_CZECH_MODEL));
        entries.push(model!(&IBM852_CZECH_MODEL));

        entries.push(model!(&WINDOWS_1250_SLOVAK_MODEL));
        entries.push(model!(&ISO_8859_2_SLOVAK_MODEL));
        entries.push(model!(&MAC_CENTRALEUROPE_SLOVAK_MODEL));
        entries.push(model!(&IBM852_SLOVAK_MODEL));

        entries.push(model!(&WINDOWS_1250_POLISH_MODEL));
        entries.push(model!(&ISO_8859_2_POLISH_MODEL));
        entries.push(model!(&ISO_8859_13_POLISH_MODEL));
        entries.push(model!(&ISO_8859_16_POLISH_MODEL));
        entries.push(model!(&MAC_CENTRALEUROPE_POLISH_MODEL));
        entries.push(model!(&IBM852_POLISH_MODEL));

        entries.push(model!(&ISO_8859_1_FINNISH_MODEL));
        entries.push(model!(&ISO_8859_4_FINNISH_MODEL));
        entries.push(model!(&ISO_8859_9_FINNISH_MODEL));
        entries.push(model!(&ISO_8859_13_FINNISH_MODEL));
        entries.push(model!(&ISO_8859_15_FINNISH_MODEL));
        entries.push(model!(&WINDOWS_1252_FINNISH_MODEL));

        entries.push(model!(&ISO_8859_1_ITALIAN_MODEL));
        entries.push(model!(&ISO_8859_3_ITALIAN_MODEL));
        entries.push(model!(&ISO_8859_9_ITALIAN_MODEL));
        entries.push(model!(&ISO_8859_15_ITALIAN_MODEL));
        entries.push(model!(&WINDOWS_1252_ITALIAN_MODEL));

        entries.push(model!(&WINDOWS_1250_CROATIAN_MODEL));
        entries.push(model!(&ISO_8859_2_CROATIAN_MODEL));
        entries.push(model!(&ISO_8859_13_CROATIAN_MODEL));
        entries.push(model!(&ISO_8859_16_CROATIAN_MODEL));
        entries.push(model!(&MAC_CENTRALEUROPE_CROATIAN_MODEL));
        entries.push(model!(&IBM852_CROATIAN_MODEL));

        entries.push(model!(&WINDOWS_1252_ESTONIAN_MODEL));
        entries.push(model!(&WINDOWS_1257_ESTONIAN_MODEL));
        entries.push(model!(&ISO_8859_4_ESTONIAN_MODEL));
        entries.push(model!(&ISO_8859_13_ESTONIAN_MODEL));
        entries.push(model!(&ISO_8859_15_ESTONIAN_MODEL));

        entries.push(model!(&ISO_8859_1_IRISH_MODEL));
        entries.push(model!(&ISO_8859_9_IRISH_MODEL));
        entries.push(model!(&ISO_8859_15_IRISH_MODEL));
        entries.push(model!(&WINDOWS_1252_IRISH_MODEL));

        entries.push(model!(&WINDOWS_1250_ROMANIAN_MODEL));
        entries.push(model!(&ISO_8859_2_ROMANIAN_MODEL));
        entries.push(model!(&ISO_8859_16_ROMANIAN_MODEL));
        entries.push(model!(&IBM852_ROMANIAN_MODEL));

        entries.push(model!(&WINDOWS_1250_SLOVENE_MODEL));
        entries.push(model!(&ISO_8859_2_SLOVENE_MODEL));
        entries.push(model!(&ISO_8859_16_SLOVENE_MODEL));
        entries.push(model!(&MAC_CENTRALEUROPE_SLOVENE_MODEL));
        entries.push(model!(&IBM852_SLOVENE_MODEL));

        entries.push(model!(&ISO_8859_1_SWEDISH_MODEL));
        entries.push(model!(&ISO_8859_4_SWEDISH_MODEL));
        entries.push(model!(&ISO_8859_9_SWEDISH_MODEL));
        entries.push(model!(&ISO_8859_15_SWEDISH_MODEL));
        entries.push(model!(&WINDOWS_1252_SWEDISH_MODEL));

        entries.push(model!(&ISO_8859_15_NORWEGIAN_MODEL));
        entries.push(model!(&ISO_8859_1_NORWEGIAN_MODEL));
        entries.push(model!(&WINDOWS_1252_NORWEGIAN_MODEL));
        entries.push(model!(&IBM865_NORWEGIAN_MODEL));

        entries.push(model!(&ISO_8859_1_ENGLISH_MODEL));
        entries.push(model!(&WINDOWS_1252_ENGLISH_MODEL));

        entries.push(model!(&WINDOWS_1251_BELARUSIAN_MODEL));
        entries.push(model!(&ISO_8859_5_BELARUSIAN_MODEL));

        entries.push(model!(&WINDOWS_1251_UKRAINIAN_MODEL));

        entries.push(model!(&WINDOWS_1251_SERBIAN_MODEL));
        entries.push(model!(&ISO_8859_5_SERBIAN_MODEL));

        entries.push(model!(&WINDOWS_1251_MACEDONIAN_MODEL));
        entries.push(model!(&IBM855_MACEDONIAN_MODEL));
        entries.push(model!(&ISO_8859_5_MACEDONIAN_MODEL));

        entries.push(model!(&ISO_8859_1_CATALAN_MODEL));
        entries.push(model!(&WINDOWS_1252_CATALAN_MODEL));

        entries.push(model!(&GEORGIAN_ACADEMY_GEORGIAN_MODEL));
        entries.push(model!(&GEORGIAN_PS_GEORGIAN_MODEL));

        // Phase-4 first-party models (tools/gen-lang-model.py): the
        // reference's 122 entries keep their exact order above; these
        // six append after them, so the compat contract (ordering,
        // best-guess fallback, tie order) is untouched by default and
        // only grows when the breadth is on.
        if full_breadth {
            use crate::data::new_models::{
                ISO_8859_14_WELSH_MODEL, KOI8_U_UKRAINIAN_MODEL, MAC_ROMAN_FRENCH_MODEL,
                MAC_ROMAN_GERMAN_MODEL, MAC_ROMAN_ITALIAN_MODEL, WINDOWS_874_THAI_MODEL,
            };
            entries.push(model!(&KOI8_U_UKRAINIAN_MODEL));
            entries.push(model!(&WINDOWS_874_THAI_MODEL));
            entries.push(model!(&ISO_8859_14_WELSH_MODEL));
            entries.push(model!(&MAC_ROMAN_FRENCH_MODEL));
            entries.push(model!(&MAC_ROMAN_GERMAN_MODEL));
            entries.push(model!(&MAC_ROMAN_ITALIAN_MODEL));
        }

        assert_eq!(
            entries.len(),
            if full_breadth { 128 } else { 122 },
            "SBCS prober count (reference 122 + breadth models)"
        );

        // Resolve the hint filter per entry: the Hebrew cluster
        // (Hebrew prober + the windows-1255 pair) runs when either of
        // its answers is allowed; every other model entry when its
        // own charset is.
        let hebrew_pair_allowed = allows_name("WINDOWS-1255") || allows_name("ISO-8859-8");
        let mut is_active = Vec::with_capacity(entries.len());
        for entry in &entries {
            let active = match entry {
                GroupEntry::Hebrew(_) => hebrew_pair_allowed,
                GroupEntry::Model(p) => match p.name_prober_index() {
                    // The windows-1255 pair behind the Hebrew prober.
                    Some(_) => hebrew_pair_allowed,
                    None => allows_name(p.charset_name()),
                },
            };
            is_active.push(active);
        }

        SbcsGroupProber {
            initial_active: is_active.clone(),
            entries,
            is_active,
            best_guess: -1,
            state: ProbingState::Detecting,
            filter_buf: Vec::new(),
            rows_buf: Vec::new(),
        }
    }

    pub(crate) fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        // A finished or rejected group is final: a FoundIt group stops
        // the whole detector, and a NotMe group has no active probers
        // left, so feeding more data changes nothing observable.
        if self.state != ProbingState::Detecting {
            return self.state;
        }
        filter_without_english_letters_into(buf, &mut self.filter_buf);
        let filtered = &self.filter_buf;
        if filtered.is_empty() {
            return self.state;
        }

        for i in 0..self.entries.len() {
            if !self.is_active[i] {
                continue;
            }
            let st = {
                // The Hebrew entry needs its model probers' states.
                let model_states = match &self.entries[i] {
                    GroupEntry::Hebrew(p) => {
                        let ls = match &self.entries[p.logical_prob] {
                            GroupEntry::Model(q) => q.state(),
                            _ => ProbingState::Detecting,
                        };
                        let vs = match &self.entries[p.visual_prob] {
                            GroupEntry::Model(q) => q.state(),
                            _ => ProbingState::Detecting,
                        };
                        Some((ls, vs))
                    }
                    _ => None,
                };
                match &mut self.entries[i] {
                    GroupEntry::Model(p) => p.handle_data(filtered),
                    GroupEntry::Hebrew(p) => {
                        let (ls, vs) = model_states
                            .unwrap_or((ProbingState::Detecting, ProbingState::Detecting));
                        p.handle_data(filtered, ls, vs)
                    }
                }
            };
            if st == ProbingState::FoundIt {
                self.best_guess = i as isize;
                self.state = ProbingState::FoundIt;
                break;
            } else if st == ProbingState::NotMe {
                self.is_active[i] = false;
                if self.is_active.iter().all(|&a| !a) {
                    self.state = ProbingState::NotMe;
                    break;
                }
            }
        }
        self.state
    }

    #[allow(dead_code)]
    pub(crate) fn state(&self) -> ProbingState {
        self.state
    }

    pub(crate) fn reset(&mut self) {
        for e in &mut self.entries {
            match e {
                GroupEntry::Model(p) => p.reset(),
                GroupEntry::Hebrew(p) => p.reset(),
            }
        }
        // Restore the construction-time (hint-filtered) activity —
        // a denied entry stays denied across reuse.
        self.is_active.copy_from_slice(&self.initial_active);
        self.best_guess = -1;
        self.state = ProbingState::Detecting;
    }

    /// Best confidence among active entries, remembering the winner.
    pub(crate) fn confidence(&mut self) -> f32 {
        match self.state {
            ProbingState::FoundIt => return 0.99,
            ProbingState::NotMe => return 0.01,
            ProbingState::Detecting => {}
        }
        let mut best_conf = 0.0f32;
        for i in 0..self.entries.len() {
            if !self.is_active[i] {
                continue;
            }
            let cf = self.entry_confidence(i);
            if best_conf < cf {
                best_conf = cf;
                self.best_guess = i as isize;
            }
        }
        best_conf
    }

    fn entry_confidence(&self, i: usize) -> f32 {
        match &self.entries[i] {
            GroupEntry::Model(p) => p.confidence(),
            GroupEntry::Hebrew(_) => {
                // Upstream's nsHebrewProber has no GetConfidence override;
                // the base class returns 0.0.
                0.0
            }
        }
    }

    /// The group reports exactly one candidate: its best entry. The
    /// confidence is the **group-level** value upstream's `DataEnd` reads
    /// from `GetConfidence(0)` — 0.99 when the group found it, 0.01 when
    /// it rejected the input, otherwise the maximum over *active*
    /// probers. The charset/language come from the best-guess prober:
    /// the confidence-scan winner, or the index-0 fallback when every
    /// active prober sits at 0.0 (a case whose group confidence is 0.0
    /// and which therefore never passes the 0.20 reporting threshold —
    /// the fallback may not leak a dead prober's frozen confidence).
    pub(crate) fn candidate(&mut self) -> Candidate {
        // Group-level confidence; the Detecting case runs the max scan,
        // which also resolves `best_guess` (upstream: GetConfidence is
        // called before GetCharSetName in DataEnd).
        let confidence = match self.state {
            ProbingState::FoundIt => 0.99,
            ProbingState::NotMe => 0.01,
            ProbingState::Detecting => self.confidence(),
        };
        if self.best_guess == -1 {
            self.best_guess = 0;
        }
        let idx = self.best_guess as usize;
        let (encoding, language) = match &self.entries[idx] {
            GroupEntry::Model(p) => {
                let encoding = match p.name_prober_index() {
                    Some(h) => {
                        // `h` is the Hebrew prober; the logical and visual
                        // windows-1255 model probers follow it.
                        let (logical_conf, visual_conf) = {
                            let lp = match &self.entries[h + 1] {
                                GroupEntry::Model(p) => p.confidence(),
                                _ => 0.0,
                            };
                            let vp = match &self.entries[h + 2] {
                                GroupEntry::Model(p) => p.confidence(),
                                _ => 0.0,
                            };
                            (lp, vp)
                        };
                        match &self.entries[h] {
                            GroupEntry::Hebrew(hp) => hp.charset_name(logical_conf, visual_conf),
                            _ => unreachable!(),
                        }
                    }
                    None => p.charset_name(),
                };
                // The language also comes through the name prober for the
                // windows-1255 pair ("he" either way).
                (encoding, p.language())
            }
            GroupEntry::Hebrew(hp) => {
                let (logical_conf, visual_conf) = {
                    let lp = match &self.entries[hp.logical_index()] {
                        GroupEntry::Model(p) => p.confidence(),
                        _ => 0.0,
                    };
                    let vp = match &self.entries[hp.visual_index()] {
                        GroupEntry::Model(p) => p.confidence(),
                        _ => 0.0,
                    };
                    (lp, vp)
                };
                (hp.charset_name(logical_conf, visual_conf), hp.language())
            }
        };
        Candidate {
            encoding,
            language: Some(language),
            confidence,
            method: Method::Statistical,
        }
    }

    /// Modern mode: expose the group's top entries, not only its
    /// winner.
    ///
    /// The compat contract reports the single best single-byte
    /// prober; Modern mode keeps that winner first (identically —
    /// including the group-level 0.99/0.01 confidence semantics) and
    /// then lists the next best entries up to
    /// [`SBCS_MODERN_CANDIDATES`] so the alternatives behind the
    /// winner are visible to callers and available to the
    /// byte-evidence tie-breaks. Equal confidences keep prober-slot
    /// order — exactly the order the compat winner scan would pick.
    pub(crate) fn candidates_modern_into(&mut self, out: &mut FixedBuf<Candidate>) {
        const SBCS_MODERN_CANDIDATES: usize = 8;
        // Resolve `best_guess` exactly like `candidate()` so the
        // winner and its group-level confidence match compat.
        let winner_conf = match self.state {
            ProbingState::FoundIt => 0.99,
            ProbingState::NotMe => 0.01,
            ProbingState::Detecting => self.confidence(),
        };
        if self.best_guess == -1 {
            self.best_guess = 0;
        }
        let winner = self.best_guess as usize;

        // Collect the active model entries in prober-slot order with
        // their per-entry names (Hebrew naming resolved through the
        // name prober, mirroring `candidate()`). `rows_buf` is the
        // reused scratch (cleared per call, capacity retained — the
        // Phase-6 allocation-free finish).
        self.rows_buf.clear();
        for i in 0..self.entries.len() {
            if !self.is_active[i] || i == winner {
                continue;
            }
            let (name, lang) = self.entry_name(i);
            let conf = self.entry_confidence(i);
            if conf > 0.0 {
                self.rows_buf.push((i, conf, name, lang));
            }
        }
        // Top-K selection instead of a full sort: the ranking only
        // needs the best SBCS_MODERN_CANDIDATES-1 rows, and a full
        // `sort_by` allocates driftsort scratch on every call (the
        // Phase-6 allocation-free finish). The ordering contract is
        // the old sort's: confidence descending, then prober-slot
        // ascending on ties.
        type Row = (usize, f32, &'static str, &'static str);
        const TOP_K: usize = SBCS_MODERN_CANDIDATES - 1;
        let mut top: [Option<Row>; TOP_K] = [None; TOP_K];
        let is_better = |a: &Row, b: &Row| a.1 > b.1 || (a.1 == b.1 && a.0 < b.0);
        for &row in self.rows_buf.iter() {
            let mut j = 0;
            while j < TOP_K && top[j].is_some() && is_better(top[j].as_ref().unwrap(), &row) {
                j += 1;
            }
            if j == TOP_K {
                continue; // the row is worse than the whole top-K
            }
            // shift the tail right and place the row
            let mut k = TOP_K - 1;
            while k > j {
                top[k] = top[k - 1];
                k -= 1;
            }
            top[j] = Some(row);
        }

        let (winner_name, winner_lang) = self.entry_name(winner);
        out.push(Candidate {
            encoding: winner_name,
            language: Some(winner_lang),
            confidence: winner_conf,
            method: Method::Statistical,
        });
        for slot in top.iter().flatten() {
            let (_, conf, name, lang) = *slot;
            out.push(Candidate {
                encoding: name,
                language: Some(lang),
                confidence: conf,
                method: Method::Statistical,
            });
        }
    }

    /// The (charset name, language) an entry would report, with the
    /// Hebrew-pair naming resolved through the name prober.
    fn entry_name(&self, i: usize) -> (&'static str, &'static str) {
        match &self.entries[i] {
            GroupEntry::Model(p) => {
                let encoding = match p.name_prober_index() {
                    Some(h) => {
                        let (logical_conf, visual_conf) = {
                            let lp = match &self.entries[h + 1] {
                                GroupEntry::Model(p) => p.confidence(),
                                _ => 0.0,
                            };
                            let vp = match &self.entries[h + 2] {
                                GroupEntry::Model(p) => p.confidence(),
                                _ => 0.0,
                            };
                            (lp, vp)
                        };
                        match &self.entries[h] {
                            GroupEntry::Hebrew(hp) => hp.charset_name(logical_conf, visual_conf),
                            _ => unreachable!(),
                        }
                    }
                    None => p.charset_name(),
                };
                (encoding, p.language())
            }
            GroupEntry::Hebrew(_) => {
                // The Hebrew entry itself never reports a candidate;
                // its model probers do (via `name_prober_index` above).
                ("WINDOWS-1255", "he")
            }
        }
    }
}

impl HebrewProber {
    fn logical_index(&self) -> usize {
        self.logical_prob
    }
    fn visual_index(&self) -> usize {
        self.visual_prob
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_has_upstream_prober_count() {
        let g = SbcsGroupProber::new();
        assert_eq!(g.entries.len(), 122);
        assert_eq!(g.is_active.iter().filter(|&&a| a).count(), 122);
    }

    #[test]
    fn every_model_charset_name_is_a_registered_encoding() {
        // The public API converts internal candidates to the typed
        // registry by compat name; every name any prober can emit
        // must therefore resolve. This walks all 122 group entries
        // (120 single-byte models + the Hebrew logical/visual pair)
        // so the conversion in `lib::report` is total by proof,
        // not assumption.
        let g = SbcsGroupProber::new();
        for entry in &g.entries {
            if let GroupEntry::Model(p) = entry {
                let name = p.charset_name();
                assert!(
                    crate::Encoding::from_name(name).is_some(),
                    "charset name {name} is missing from the encoding registry"
                );
            }
        }
        // The Hebrew prober decides between these two names at
        // finish time; both must resolve too.
        assert!(crate::Encoding::from_name("WINDOWS-1255").is_some());
        assert!(crate::Encoding::from_name("ISO-8859-8").is_some());
    }

    #[test]
    fn hebrew_final_letter_decision() {
        let mut h = HebrewProber::new(0, 0);
        // Word ending with a final letter (logical).
        h.handle_data(
            b"\xEB\xE0\xE9\xED ",
            ProbingState::Detecting,
            ProbingState::Detecting,
        );
        assert!(h.final_char_logical_score >= 1);
        assert_eq!(h.charset_name(0.5, 0.5), "WINDOWS-1255");
    }

    #[test]
    fn denied_entries_never_run_instrumentation() {
        // Instrumentation: entries denied by the hint filter start
        // inactive, are never fed (total_char stays zero — the model
        // never saw a byte), survive resets, and never win. KOI8-R on
        // its own corpus sample answers KOI8-R unhinted.
        let path = format!("{}/tests/corpus/ru/koi8-r.txt", env!("CARGO_MANIFEST_DIR"));
        let data = std::fs::read(&path).unwrap();
        let mut g = SbcsGroupProber::new();
        g.handle_data(&data);
        assert_eq!(g.candidate().encoding, "KOI8-R");

        let mut mask = [true; crate::encoding::N_ENCODINGS];
        mask[crate::Encoding::Koi8R as usize] = false;
        let mut g2 = SbcsGroupProber::new_filtered(&mask, false);
        // Entry 1 is the KOI8-R model in the constructor order above.
        assert!(!g2.is_active[1], "the KOI8-R entry must start inactive");
        g2.handle_data(&data);
        // The denied model never ran — zero bytes through its map:
        match &g2.entries[1] {
            GroupEntry::Model(p) => {
                assert_eq!(p.total_char, 0, "denied model must never be fed");
            }
            _ => panic!("entry 1 must be the KOI8-R model"),
        }
        // And it does not win the group (windows-1251's cluster is
        // the next-best reading of these bytes):
        assert_ne!(g2.candidate().encoding, "KOI8-R");

        // Reset restores the filtered activity, not all-true.
        g2.reset();
        assert!(!g2.is_active[1]);
    }

    #[test]
    fn hebrew_cluster_filters_on_either_answer() {
        // Denying only WINDOWS-1255 keeps the Hebrew cluster alive
        // (it can still answer ISO-8859-8); denying both kills it.
        let mut one = [true; crate::encoding::N_ENCODINGS];
        one[crate::Encoding::Windows1255 as usize] = false;
        let g = SbcsGroupProber::new_filtered(&one, false);
        // The Hebrew prober slot (11) and its windows-1255 pair (12/13)
        // stay active:
        assert!(g.is_active[11] && g.is_active[12] && g.is_active[13]);

        let mut both = [true; crate::encoding::N_ENCODINGS];
        both[crate::Encoding::Windows1255 as usize] = false;
        both[crate::Encoding::Iso8859_8 as usize] = false;
        let g2 = SbcsGroupProber::new_filtered(&both, false);
        assert!(!g2.is_active[11] && !g2.is_active[12] && !g2.is_active[13]);
        // IBM-862 logical/visual (14/15) are independent of the pair:
        assert!(g2.is_active[14] && g2.is_active[15]);
    }
}
