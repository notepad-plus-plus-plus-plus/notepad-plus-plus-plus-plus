//! Fuzzy matching and ranking for the application's navigation surfaces.
//!
//! The Document Switcher (and any future overlay that narrows a list from
//! typed text) ranks its entries through this module. The engine is
//! deliberately simple and deterministic: a case-insensitive subsequence
//! match scored by alignment quality, with a recency tiebreak applied by
//! [`rank`]. No dynamic-programming table is built — the inputs are short
//! labels and path descriptions over bounded candidate lists, where a
//! rightmost-greedy match with two adjacency-tightening passes gives the
//! same practical ordering at a fraction of the cost.
//!
//! # Alignment
//!
//! [`fuzzy_match`] first validates the subsequence right-to-left (each
//! query character takes the latest occurrence still before the previous
//! match), then tightens the alignment twice: a forward pass pulls each
//! match onto the slot right after its predecessor when that slot holds
//! the right character, and a backward pass does the same from the right.
//! Together they turn the loosest valid alignment into the tightest local
//! one — `funct` over `function_list.rs` ends up on the word's first five
//! characters, `ab` over `aXbYab` on the contiguous pair.
//!
//! # Scoring model
//!
//! A candidate matches when every query character appears in order
//! (subsequence), case-insensitively. The score then rewards alignment:
//!
//! * word boundaries — a match at the start of the haystack, after a
//!   separator (`/`, `\`, `_`, `.`, `-`, ` `, `:`) or at a camelCase hump
//!   scores higher ([`BOUNDARY_BONUS`]);
//! * consecutive runs — each match adjacent to the previous one scores
//!   higher ([`CONSECUTIVE_BONUS`]);
//! * acronyms — queries made of word-initial characters (`nvme` for
//!   `NameVirtualMemoryEngine`) pick up the boundary bonus at every
//!   initial, which is what makes acronym queries rank whole words;
//! * exact case — a character that also matches case-sensitively adds
//!   [`CASE_BONUS`], so a file's own capitalization wins ties;
//! * gaps — the score subtracts a small penalty per skipped character
//!   ([`GAP_PENALTY`]), keeping matches tight;
//! * anchors — the query's first character matching at offset 0 adds
//!   [`PREFIX_BONUS`].
//!
//! All matches beat all non-matches regardless of score; the score only
//! orders matches against each other.
//!
//! # Highlighting
//!
//! [`FuzzyMatch::indices`] carries the byte offset of every matched
//! character, in query order, so an interface can highlight the matched
//! parts of the label. Offsets land on character boundaries by
//! construction.
//!
//! # Case folding
//!
//! Matching folds each character individually
//! (`char::to_lowercase().next()`), never the whole string, so character
//! positions in the haystack stay stable — a string-level fold can change
//! the character count (`ß` uppercases to two characters) and corrupt
//! every offset.

/// Score added when a matched character also matches case-sensitively.
pub const CASE_BONUS: i64 = 4;
/// Score added for a match at a word boundary (start, separator, hump).
pub const BOUNDARY_BONUS: i64 = 24;
/// Score added for each matched character adjacent to the previous match.
pub const CONSECUTIVE_BONUS: i64 = 14;
/// Score added when the query's first character matches at offset 0.
pub const PREFIX_BONUS: i64 = 30;
/// Score removed per haystack character skipped between matches.
pub const GAP_PENALTY: i64 = 2;

/// Separators that start a new word for boundary scoring.
const SEPARATORS: [char; 7] = ['/', '\\', '_', '.', '-', ' ', ':'];

/// One fuzzy match: the alignment score and the matched byte offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuzzyMatch {
    /// The alignment score. Only relative order is meaningful; every
    /// returned match outranks every non-match.
    pub score: i64,
    /// The byte offset of each matched character, in query order. Each
    /// offset sits on a character boundary.
    pub indices: Vec<usize>,
}

/// Matches `needle` against `haystack` as a case-insensitive subsequence.
///
/// Returns `None` when the needle's characters do not all appear in order.
/// An empty needle matches everything with score 0 and no indices. Both
/// inputs are treated as sequences of `char`; the returned offsets are
/// byte offsets into `haystack`.
pub fn fuzzy_match(haystack: &str, needle: &str) -> Option<FuzzyMatch> {
    if needle.is_empty() {
        return Some(FuzzyMatch {
            score: 0,
            indices: Vec::new(),
        });
    }
    let hay_chars: Vec<char> = haystack.chars().collect();
    let hay_lower: Vec<char> = hay_chars
        .iter()
        .map(|character| character.to_lowercase().next().unwrap_or(*character))
        .collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    let needle_lower: Vec<char> = needle_chars
        .iter()
        .map(|character| character.to_lowercase().next().unwrap_or(*character))
        .collect();

    // Rightmost greedy match: the last query character takes the latest
    // haystack slot, the one before it the latest slot still free, and so
    // on. This alignment starts as close to the tail as the subsequence
    // allows, which the tightening passes then pull into runs.
    let mut alignment = vec![0usize; needle_lower.len()];
    let mut cursor = hay_lower.len();
    for position in (0..needle_lower.len()).rev() {
        let mut found = None;
        while cursor > 0 {
            cursor -= 1;
            if hay_lower[cursor] == needle_lower[position] {
                found = Some(cursor);
                break;
            }
        }
        alignment[position] = found?;
    }

    // Forward pass: pull each match onto the slot directly after its
    // predecessor when that slot holds the right character, closing gaps.
    for position in 1..alignment.len() {
        let slot = alignment[position - 1] + 1;
        if alignment[position] > slot && hay_lower[slot] == needle_lower[position] {
            alignment[position] = slot;
        }
    }
    // Backward pass: the mirror image, pulling each match onto the slot
    // directly before its successor.
    for position in (0..alignment.len() - 1).rev() {
        let slot = alignment[position + 1] - 1;
        if alignment[position] < slot && hay_lower[slot] == needle_lower[position] {
            alignment[position] = slot;
        }
    }

    let score = score_alignment(&alignment, &needle_chars, &hay_chars, &hay_lower);
    let byte_offsets: Vec<usize> = haystack
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(haystack.len()))
        .collect();
    let indices = alignment.iter().map(|&index| byte_offsets[index]).collect();
    Some(FuzzyMatch { score, indices })
}

/// Scores one alignment: boundary, run, case, anchor, and gap terms.
fn score_alignment(
    alignment: &[usize],
    needle_chars: &[char],
    hay_chars: &[char],
    hay_lower: &[char],
) -> i64 {
    let mut score = 0i64;
    let mut previous: Option<usize> = None;
    for (position, &index) in alignment.iter().enumerate() {
        let matched = hay_lower[index];

        if position == 0 && index == 0 {
            score += PREFIX_BONUS;
        }
        if index == 0 {
            score += BOUNDARY_BONUS;
        } else if SEPARATORS.contains(&hay_lower[index - 1]) {
            score += BOUNDARY_BONUS;
        } else if hay_chars[index - 1].is_lowercase() && hay_chars[index].is_uppercase() {
            // camelCase hump: the original characters decide — the folded
            // copy lost the case, and mixing the two made every pair in
            // an all-caps word read as a hump.
            score += BOUNDARY_BONUS;
        }
        if let Some(previous_index) = previous {
            if previous_index + 1 == index {
                score += CONSECUTIVE_BONUS;
            } else {
                score -= GAP_PENALTY * (index - previous_index - 1) as i64;
            }
        }
        if let Some(&original) = hay_chars.get(index)
            && original.is_alphabetic()
            && original == needle_chars[position]
        {
            score += CASE_BONUS;
        }
        previous = Some(index);
    }
    score
}

/// One entry a ranking consumes: the display name, a longer description
/// (usually a path), and how recently the entry was used (0 = most
/// recent; the exact scale is the caller's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RankItem {
    /// The primary label, usually a file name or title.
    pub name: String,
    /// The secondary text, usually a path. A name-only match outranks a
    /// description-only match; both are searched.
    pub description: String,
    /// Recency rank; 0 is the most recent entry.
    pub recency: usize,
}

/// One ranked result: the item's index in the input slice, its combined
/// score, and the matched byte offsets for both fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ranked {
    /// The index of the item in the input slice.
    pub index: usize,
    /// The combined score (name matches weigh more than description
    /// matches). 0 when the query is empty.
    pub score: i64,
    /// Matched byte offsets inside `item.name`, in query order.
    pub name_indices: Vec<usize>,
    /// Matched byte offsets inside `item.description`, in query order.
    pub description_indices: Vec<usize>,
}

/// How much a name match weighs relative to a description match.
const NAME_WEIGHT: i64 = 4;
/// The recency bonus: earlier entries (smaller `recency`) rank above
/// later ones on equal fuzzy scores. One bonus step per entry, bounded so
/// a late recency streak cannot outweigh a real score difference.
const RECENCY_BONUS: i64 = 8;
/// The recency bonus stops growing after this many entries.
const RECENCY_STEPS: usize = 8;

/// Ranks `items` against `query`, best first.
///
/// An empty (or whitespace-only) query keeps the input order — which the
/// caller arranges as recency order — with score 0 and no highlight
/// indices. Otherwise every item is fuzzy-matched against its name and
/// description: a name match's score is multiplied by [`NAME_WEIGHT`], a
/// description-only match contributes its raw score, and the recency rank
/// adds a bounded bonus ([`RECENCY_BONUS`] per step for the first
/// [`RECENCY_STEPS`] steps). Items that match neither field are dropped.
pub fn rank(items: &[RankItem], query: &str) -> Vec<Ranked> {
    if query.trim().is_empty() {
        return items
            .iter()
            .enumerate()
            .map(|(index, _)| Ranked {
                index,
                score: 0,
                name_indices: Vec::new(),
                description_indices: Vec::new(),
            })
            .collect();
    }

    let mut ranked: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let name = fuzzy_match(&item.name, query);
            let description = fuzzy_match(&item.description, query);
            let (mut score, name_indices, description_indices) = match (name, description) {
                (Some(name), Some(description)) => (
                    name.score * NAME_WEIGHT + description.score,
                    name.indices,
                    description.indices,
                ),
                (Some(name), None) => (name.score * NAME_WEIGHT, name.indices, Vec::new()),
                (None, Some(description)) => (description.score, Vec::new(), description.indices),
                (None, None) => return None,
            };
            let steps = item.recency.min(RECENCY_STEPS);
            score += RECENCY_BONUS * (RECENCY_STEPS - steps) as i64;
            Some(Ranked {
                index,
                score,
                name_indices,
                description_indices,
            })
        })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.index.cmp(&right.index))
    });
    ranked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matched(haystack: &str, needle: &str) -> FuzzyMatch {
        fuzzy_match(haystack, needle).expect("needle is a subsequence")
    }

    fn offsets(haystack: &str, needle: &str) -> Vec<usize> {
        matched(haystack, needle).indices
    }

    #[test]
    fn empty_query_matches_everything_without_indices() {
        let result = fuzzy_match("anything", "").expect("empty needle matches");
        assert_eq!(result.score, 0);
        assert!(result.indices.is_empty());
    }

    #[test]
    fn non_subsequence_is_no_match() {
        assert!(fuzzy_match("main.rs", "zx").is_none());
        // Order matters: there is no 'q' after the last 'm' in "main".
        assert!(fuzzy_match("main", "mq").is_none());
    }

    #[test]
    fn prefix_match_outscores_scattered_match() {
        // The scattered haystack keeps its characters mid-word: no
        // separators to hand the scattered match boundary bonuses.
        let prefix = matched("session.rs", "ses");
        let scattered = matched("sxeqes", "ses");
        assert!(
            prefix.score > scattered.score,
            "prefix {} should beat scattered {}",
            prefix.score,
            scattered.score
        );
    }

    #[test]
    fn tightening_pulls_the_tail_into_the_run() {
        // The rightmost pass picks the trailing t; the forward pass pulls
        // it onto the word's own "funct".
        assert_eq!(offsets("function_list.rs", "funct"), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn contiguous_run_outscores_gaps() {
        // The gappy haystack buries every needle character mid-word, so
        // the gaps cost score and buy nothing back.
        let tight = matched("function_list.rs", "funct");
        let loose = matched("fxunxcxt.rs", "funct");
        assert!(tight.score > loose.score);
    }

    #[test]
    fn word_boundary_beats_middle_of_word() {
        // "shell" after the separator outranks the buried run.
        let boundary = matched("app-shell.rs", "shell");
        let middle = matched("seashell.rs", "shell");
        assert!(boundary.score > middle.score);
        assert_eq!(offsets("seashell.rs", "shell"), vec![3, 4, 5, 6, 7]);
    }

    #[test]
    fn camel_hump_is_a_boundary() {
        // Same word, same alignment — the only difference is the camel
        // hump in front of the matched word.
        let hump = matched("myWitch", "witch");
        let buried = matched("mywitch", "witch");
        assert!(hump.score > buried.score);
        assert_eq!(hump.indices, buried.indices);
    }

    #[test]
    fn acronym_query_outscores_a_buried_scramble() {
        let initials = matched("NameVirtualMemoryEngine", "nvme");
        // The match walks the words in order and starts on the 'N'.
        assert_eq!(initials.indices.first(), Some(&0));
        assert!(
            initials.indices.windows(2).all(|pair| pair[0] < pair[1]),
            "the alignment stays a subsequence"
        );
        // The same letters with every word initial buried mid-word score
        // lower: the acronym's boundary bonuses have nowhere to land.
        let buried = matched("xNamexVirtualxMemoryxEngine", "nvme");
        assert!(
            initials.score > buried.score,
            "initials {} should beat the buried scramble {}",
            initials.score,
            buried.score
        );
    }

    #[test]
    fn typed_case_wins_ties() {
        // The needle's own case decides the bonus: a lowercase query
        // scores the lowercase file higher.
        let typed = matched("readme.md", "read");
        let different = matched("README.md", "read");
        assert!(
            typed.score > different.score,
            "the case-matching prefix {} should beat the inverted one {}",
            typed.score,
            different.score
        );
    }

    #[test]
    fn refinement_prefers_the_contiguous_tail() {
        // The rightmost match lands on the trailing pair outright, and
        // the passes keep it there.
        assert_eq!(offsets("aXbYab", "ab"), vec![4, 5]);
    }

    #[test]
    fn multi_byte_offsets_stay_on_boundaries() {
        // "é" occupies two bytes; a query through it lands on boundaries.
        let indices = offsets("café薄menu", "cm");
        assert_eq!(indices, vec![0, "café薄".len()]);
    }

    #[test]
    fn case_folding_never_shifts_character_positions() {
        // "ß" uppercases to two characters; a string-level fold would
        // shift every later offset. Per-character folding does not.
        let indices = offsets("Äpfel", "äp");
        assert_eq!(indices, vec![0, 2]);
        // ß has no case-fold counterpart for 's' — the subsequence simply
        // does not match, in either direction.
        assert!(fuzzy_match("Straße", "STRASSE").is_none());
        assert!(fuzzy_match("STRASSE", "straße").is_none());
    }

    #[test]
    fn empty_query_keeps_recency_order() {
        let items = vec![
            RankItem {
                name: "zeta.txt".into(),
                description: "/tmp/zeta.txt".into(),
                recency: 2,
            },
            RankItem {
                name: "alpha.rs".into(),
                description: "/src/alpha.rs".into(),
                recency: 0,
            },
        ];
        let ranked = rank(&items, "  ");
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].index, 0, "input order is preserved");
        assert_eq!(ranked[0].score, 0);
        assert!(ranked[0].name_indices.is_empty());
    }

    #[test]
    fn name_match_outranks_description_match() {
        let items = vec![
            RankItem {
                name: "reader.rs".into(),
                description: "/deeply/nested/readme/reader.rs".into(),
                recency: 9,
            },
            RankItem {
                name: "unrelated.rs".into(),
                description: "/read/bin/readtool".into(),
                recency: 0,
            },
        ];
        let ranked = rank(&items, "read");
        assert_eq!(ranked[0].index, 0, "the name match wins despite recency");
        assert_eq!(ranked[0].name_indices, vec![0, 1, 2, 3]);
    }

    #[test]
    fn recency_breaks_score_ties() {
        let items = vec![
            RankItem {
                name: "notes.md".into(),
                description: "/b/notes.md".into(),
                recency: 5,
            },
            RankItem {
                name: "notes.md".into(),
                description: "/a/notes.md".into(),
                recency: 0,
            },
        ];
        let ranked = rank(&items, "notes");
        // Identical names and equally tight descriptions: the more recent
        // entry (recency 0) comes first.
        assert_eq!(ranked[0].index, 1);
    }

    #[test]
    fn non_matching_items_are_dropped() {
        let items = vec![RankItem {
            name: "alpha.rs".into(),
            description: "/src/alpha.rs".into(),
            recency: 0,
        }];
        assert!(rank(&items, "zzz").is_empty());
    }

    #[test]
    fn rankings_are_stable_for_equal_scores() {
        let items = vec![
            RankItem {
                name: "aa".into(),
                description: String::new(),
                recency: 3,
            },
            RankItem {
                name: "aa".into(),
                description: String::new(),
                recency: 1,
            },
            RankItem {
                name: "aa".into(),
                description: String::new(),
                recency: 2,
            },
        ];
        let ranked = rank(&items, "a");
        let order: Vec<usize> = ranked.iter().map(|entry| entry.index).collect();
        assert_eq!(order, vec![1, 2, 0], "recency orders equal scores");
    }
}
