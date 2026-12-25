//! Fuzzy matching and ranking for the application's navigation surfaces.
//!
//! The Document Switcher (and any future overlay that narrows a list from
//! typed text) ranks its entries through this module. A candidate matches
//! when every query character appears in order (a case-insensitive
//! subsequence); among matches, a dynamic-programming alignment finds the
//! one with the highest score under the model below, so the highlighted
//! alignment is the best one the scoring model allows — never the accident
//! of a greedy walk.
//!
//! # Why dynamic programming
//!
//! A rightmost-greedy match with local tightening passes can miss the
//! best global alignment: in `abab`, the query `ab` greedy-aligns onto
//! the trailing pair while the prefix pair scores higher, and in
//! `seashell.rs` the query `shell` greedy-aligns onto the boundary `s`
//! plus a run while the tight middle run scores higher. The DP maximises
//! the documented score exactly (verified against brute-force
//! enumeration in the tests), in O(len(haystack) × len(needle)) — the
//! needle is short (a typed query), the haystack is a label or path, so
//! the table is a few hundred cells.
//!
//! # Scoring model
//!
//! The score orders matches against each other; every match outranks
//! every non-match. For one alignment (the matched haystack positions
//! `i₀ < i₁ < …` for query characters `q₀ < q₁ < …`):
//!
//! * word boundaries — a match at the haystack's start, directly after a
//!   separator (`/`, `\`, `_`, `.`, `-`, ` `, `:`), or at a camelCase hump
//!   scores [`BOUNDARY_BONUS`] ([`score_at`] decides per haystack
//!   position);
//! * consecutive runs — each match adjacent to the previous one scores
//!   [`CONSECUTIVE_BONUS`];
//! * acronyms — queries made of word-initial characters (`nvme` for
//!   `NameVirtualMemoryEngine`) collect the boundary bonus at every
//!   initial, which is what makes acronym queries rank whole words;
//! * exact case — a character that also matches case-sensitively adds
//!   [`CASE_BONUS`], so a file's own capitalization wins ties;
//! * gaps — the score subtracts [`GAP_PENALTY`] per skipped haystack
//!   character between matches, keeping matches tight;
//! * anchors — the query's first character matching at offset 0 adds
//!   [`PREFIX_BONUS`], a small tiebreak toward prefix matches on top of
//!   the boundary bonus they already collect.
//!
//! # Determinism
//!
//! The DP breaks score ties toward the tighter alignment (consecutive
//! before gapped, earlier haystack position otherwise), so identical
//! inputs always produce identical highlights.
//!
//! # Highlighting
//!
//! [`FuzzyMatch::indices`] carries the byte offset of every matched
//! character, in query order, so an interface can highlight the matched
//! parts of the label. Offsets land on character boundaries by
//! construction — positions are tracked as character indices and mapped
//! to byte offsets once at the end.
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
pub const CONSECUTIVE_BONUS: i64 = 20;
/// Score added when the query's first character matches at offset 0.
pub const PREFIX_BONUS: i64 = 2;
/// Score removed per haystack character skipped between matches.
pub const GAP_PENALTY: i64 = 8;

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

/// Folds one character the way matching compares them: the first
/// lowercase variant, or the character itself when it has none.
fn fold(character: char) -> char {
    character.to_lowercase().next().unwrap_or(character)
}

/// The alignment bonus a haystack position carries: word boundary
/// (start, separator, camel hump) or nothing.
fn boundary_bonus(position: usize, hay_chars: &[char]) -> i64 {
    if position == 0
        || SEPARATORS.contains(&fold(hay_chars[position - 1]))
        || (hay_chars[position - 1].is_lowercase() && hay_chars[position].is_uppercase())
    {
        BOUNDARY_BONUS
    } else {
        0
    }
}

/// The exact-case bonus of matching haystack `position` with query
/// `query_position`.
fn case_bonus(
    position: usize,
    hay_chars: &[char],
    query_position: usize,
    needle_chars: &[char],
) -> i64 {
    let original = hay_chars[position];
    if original.is_alphabetic() && original == needle_chars[query_position] {
        CASE_BONUS
    } else {
        0
    }
}

/// The full score of one complete alignment, applying the documented
/// model directly. The DP's optimum equals this function's maximum over
/// all subsequence alignments — the optimality property test proves it
/// by enumeration.
fn score_alignment(alignment: &[usize], needle_chars: &[char], hay_chars: &[char]) -> i64 {
    let mut score = 0i64;
    let mut previous: Option<usize> = None;
    for (position, &index) in alignment.iter().enumerate() {
        if position == 0 && index == 0 {
            score += PREFIX_BONUS;
        }
        score += boundary_bonus(index, hay_chars);
        if let Some(previous_index) = previous {
            if previous_index + 1 == index {
                score += CONSECUTIVE_BONUS;
            } else {
                score -= GAP_PENALTY * (index - previous_index - 1) as i64;
            }
        }
        score += case_bonus(index, hay_chars, position, needle_chars);
        previous = Some(index);
    }
    score
}

/// Reusable DP workspace so ranking a large candidate set does not
/// allocate per candidate. [`rank`] creates one and drives every
/// candidate through it; [`fuzzy_match`] builds a throwaway one.
#[derive(Default)]
struct Scratch {
    hay_chars: Vec<char>,
    hay_lower: Vec<char>,
    byte_offsets: Vec<usize>,
    /// The DP's two swapped rows: the current query character's scores
    /// and the previous one's.
    row: Vec<Option<i64>>,
    previous_row: Vec<Option<i64>>,
    /// One parent per (query position, haystack position): where the
    /// previous query character matched.
    parents: Vec<usize>,
    /// The running maximum of `S[p][j-1] + GAP_PENALTY * p` over
    /// `p <= i`, with the position that achieved it. Folding the gap
    /// term this way turns "try every previous match position" into an
    /// O(1) lookup.
    running: Vec<Option<(i64, usize)>>,
    alignment: Vec<usize>,
}

/// Matches `needle` against `haystack` as a case-insensitive subsequence.
///
/// Returns `None` when the needle's characters do not all appear in
/// order. An empty needle matches everything with score 0 and no
/// indices. Both inputs are treated as sequences of `char`; the returned
/// offsets are byte offsets into `haystack`. Among all subsequence
/// alignments the returned one maximises the documented score.
pub fn fuzzy_match(haystack: &str, needle: &str) -> Option<FuzzyMatch> {
    let mut scratch = Scratch::default();
    let (score, alignment) = fuzzy_match_into(&mut scratch, haystack, needle)?;
    let indices = alignment
        .into_iter()
        .map(|index| scratch.byte_offsets[index])
        .collect();
    Some(FuzzyMatch { score, indices })
}

/// The DP core: best alignment score plus the matched character
/// positions, reusing the caller's scratch buffers.
fn fuzzy_match_into(
    scratch: &mut Scratch,
    haystack: &str,
    needle: &str,
) -> Option<(i64, Vec<usize>)> {
    if needle.is_empty() {
        scratch.byte_offsets.clear();
        scratch.byte_offsets.extend(
            haystack
                .char_indices()
                .map(|(byte, _)| byte)
                .chain(std::iter::once(haystack.len())),
        );
        return Some((0, Vec::new()));
    }
    let needle_chars: Vec<char> = needle.chars().collect();
    scratch.hay_chars.clear();
    scratch.hay_chars.extend(haystack.chars());
    if needle_chars.len() > scratch.hay_chars.len() {
        return None;
    }
    scratch.hay_lower.clear();
    scratch
        .hay_lower
        .extend(scratch.hay_chars.iter().map(|&c| fold(c)));
    // Byte offsets for the final index mapping, one per character plus
    // the end sentinel.
    scratch.byte_offsets.clear();
    scratch.byte_offsets.extend(
        haystack
            .char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(haystack.len())),
    );

    // Early rejection: every folded query character must appear in the
    // haystack at least once. Not sufficient for a match (order still
    // matters — the DP settles that), but cheap and prunes most
    // non-matches before any table is built.
    for &character in &needle_chars {
        if !scratch.hay_lower.contains(&fold(character)) {
            return None;
        }
    }

    // The DP walks the needle one character per row. Row `j` holds, for
    // every haystack position `i`, the best score of aligning the first
    // `j + 1` query characters with the character at `i` matched last —
    // `None` where the pair cannot match or no alignment reaches it.
    let n = needle_chars.len();
    let m = scratch.hay_chars.len();
    scratch.row.clear();
    scratch.row.resize(m, None);
    scratch.previous_row.clear();
    scratch.previous_row.resize(m, None);
    scratch.parents.clear();
    scratch.parents.resize(n * m, 0);
    scratch.running.clear();
    scratch.running.resize(m, None);
    scratch.alignment.clear();
    scratch.alignment.resize(n, 0);

    for query_position in 0..n {
        let needle_character = fold(needle_chars[query_position]);
        {
            let (row, previous_row, hay_chars, hay_lower, parents) = (
                &mut scratch.row,
                &mut scratch.previous_row,
                &scratch.hay_chars,
                &scratch.hay_lower,
                &mut scratch.parents,
            );
            for position in 0..m {
                if hay_lower[position] != needle_character {
                    row[position] = None;
                    continue;
                }
                let position_score = boundary_bonus(position, hay_chars)
                    + case_bonus(position, hay_chars, query_position, &needle_chars)
                    + if query_position == 0 && position == 0 {
                        PREFIX_BONUS
                    } else {
                        0
                    };
                // Gap match: any earlier alignment of the query so far,
                // with the skipped characters between the two matches
                // penalised.
                let mut best: Option<(i64, usize)> = None;
                if query_position > 0 {
                    if let Some(&Some((running_max, running_position))) =
                        position.checked_sub(1).and_then(|i| scratch.running.get(i))
                    {
                        best = Some((
                            running_max - GAP_PENALTY * (position - 1) as i64 + position_score,
                            running_position,
                        ));
                    }
                } else {
                    // The first query character starts an alignment here
                    // on its own position score.
                    best = Some((position_score, 0));
                }
                // Consecutive match: the previous query character matched
                // at `position - 1`. Ties prefer the tighter alignment.
                if query_position > 0
                    && position > 0
                    && let Some(Some(previous_score)) = previous_row.get(position - 1)
                {
                    let consecutive = previous_score + CONSECUTIVE_BONUS + position_score;
                    match best {
                        Some((score, _)) if score >= consecutive => {}
                        _ => best = Some((consecutive, position - 1)),
                    }
                }
                match best {
                    Some((score, parent)) => {
                        row[position] = Some(score);
                        parents[query_position * m + position] = parent;
                    }
                    None => row[position] = None,
                }
            }
        }
        // Extend the running maximum with this row's scores: the next
        // query character's gap matches look up `S[p][j] + G*p` here.
        {
            let (row, running) = (&scratch.row, &mut scratch.running);
            let mut best: Option<(i64, usize)> = None;
            for position in 0..m {
                if let Some(score) = row[position] {
                    let candidate = (score + GAP_PENALTY * position as i64, position);
                    best = Some(match best {
                        Some(existing) if existing.0 >= candidate.0 => existing,
                        _ => candidate,
                    });
                }
                running[position] = best;
            }
        }
        // The row just computed becomes the previous row for the next
        // query character.
        std::mem::swap(&mut scratch.row, &mut scratch.previous_row);
    }

    // After the final swap, the last computed row lives in
    // `previous_row`. Its best cell reconstructs the alignment.
    let mut end: Option<(i64, usize)> = None;
    for (position, cell) in scratch.previous_row.iter().enumerate().take(m) {
        if let Some(score) = cell {
            end = match end {
                Some((best_score, _)) if best_score >= *score => end,
                _ => Some((*score, position)),
            };
        }
    }
    let (score, mut position) = end?;
    {
        let (parents, alignment) = (&scratch.parents, &mut scratch.alignment);
        for query_position in (0..n).rev() {
            alignment[query_position] = position;
            if query_position > 0 {
                position = parents[query_position * m + position];
            }
        }
    }
    let alignment = scratch.alignment.clone();
    debug_assert_eq!(
        score_alignment(&alignment, &needle_chars, &scratch.hay_chars),
        score,
        "the DP's score equals the documented scorer's"
    );
    Some((score, alignment))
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

    // One DP workspace drives every candidate: no per-candidate
    // allocation beyond the highlight indices of actual matches.
    let mut scratch = Scratch::default();
    let mut ranked: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            let name =
                fuzzy_match_into(&mut scratch, &item.name, query).map(|(score, alignment)| {
                    (
                        score,
                        alignment
                            .into_iter()
                            .map(|position| scratch.byte_offsets[position])
                            .collect::<Vec<usize>>(),
                    )
                });
            let description = fuzzy_match_into(&mut scratch, &item.description, query).map(
                |(score, alignment)| {
                    (
                        score,
                        alignment
                            .into_iter()
                            .map(|position| scratch.byte_offsets[position])
                            .collect::<Vec<usize>>(),
                    )
                },
            );
            let (mut score, name_indices, description_indices) = match (name, description) {
                (
                    Some((name_score, name_indices)),
                    Some((description_score, description_indices)),
                ) => (
                    name_score * NAME_WEIGHT + description_score,
                    name_indices,
                    description_indices,
                ),
                (Some((name_score, name_indices)), None) => {
                    (name_score * NAME_WEIGHT, name_indices, Vec::new())
                }
                (None, Some((description_score, description_indices))) => {
                    (description_score, Vec::new(), description_indices)
                }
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
        // The optimal alignment of `funct` over `function_list.rs` sits
        // on the word's own first five characters.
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
        // Among the alignments of `ab` over `aXbYab`, the contiguous
        // tail pair outscores the prefix pair stretched across the hump.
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

    // --- the dynamic program's own guarantees ---

    /// Enumerates every subsequence alignment of `needle` in `haystack`
    /// and scores each with the documented model. The DP's result must
    /// equal the best of them — optimality against brute force, not
    /// against a second implementation of the same walk.
    fn brute_force_best(haystack: &str, needle: &str) -> Option<(i64, Vec<usize>)> {
        let hay_chars: Vec<char> = haystack.chars().collect();
        let needle_chars: Vec<char> = needle.chars().collect();
        if needle_chars.is_empty() {
            return Some((0, Vec::new()));
        }
        let mut best: Option<(i64, Vec<usize>)> = None;
        let mut alignment = Vec::new();
        fn walk(
            hay: &[char],
            needle: &[char],
            position: usize,
            alignment: &mut Vec<usize>,
            best: &mut Option<(i64, Vec<usize>)>,
        ) {
            if alignment.len() == needle.len() {
                let score = score_alignment(alignment, needle, hay);
                // Ties keep the earliest alignment, matching the DP's
                // own tie-break.
                let better = match best {
                    Some((current, _)) => score > *current,
                    None => true,
                };
                if better {
                    *best = Some((score, alignment.clone()));
                }
                return;
            }
            let character = fold(needle[alignment.len()]);
            for index in position..hay.len() {
                if fold(hay[index]) == character {
                    alignment.push(index);
                    walk(hay, needle, index + 1, alignment, best);
                    alignment.pop();
                }
            }
        }
        walk(&hay_chars, &needle_chars, 0, &mut alignment, &mut best);
        best
    }

    #[test]
    fn the_dp_finds_the_brute_force_optimum() {
        // Adversarial shapes: repeated characters that trap greedy
        // walks, humps that tempt boundary bonuses away from runs, and
        // near-multiplicity edges where the multiset check must not
        // reject valid matches.
        let cases = [
            ("abab", "ab"),
            ("aXbYab", "ab"),
            ("xxaxxayxa", "aya"),
            ("function_list.rs", "funct"),
            ("app-shell.rs", "shell"),
            ("seashell.rs", "shell"),
            ("NameVirtualMemoryEngine", "nvme"),
            ("mmmmm", "mm"),
            ("abcabc", "acb"),
            ("a_b-c.d e:f", "_bce"),
            ("Äpfel", "äp"),
            ("café薄menu", "cm"),
            ("main.rs", "in"),
            ("shell", "shell"),
            ("shel", "shell"),
        ];
        for (haystack, needle) in cases {
            let expected = brute_force_best(haystack, needle);
            let actual = fuzzy_match(haystack, needle);
            match (expected, actual) {
                (None, None) => {}
                (Some((score, alignment)), Some(matched)) => {
                    assert_eq!(
                        matched.score, score,
                        "score mismatch for {haystack:?} / {needle:?}"
                    );
                    let hay_chars: Vec<char> = haystack.chars().collect();
                    let needle_chars: Vec<char> = needle.chars().collect();
                    assert_eq!(
                        score_alignment(&alignment, &needle_chars, &hay_chars),
                        matched.score
                    );
                }
                (expected, actual) => {
                    panic!(
                        "match presence mismatch for {haystack:?} / {needle:?}: {expected:?} vs {actual:?}"
                    )
                }
            }
        }
    }

    #[test]
    fn the_dp_escapes_the_rightmost_greedy_trap() {
        // Greedy walks take the trailing pair; the optimal alignment is
        // the anchored prefix pair (boundary + prefix outrun the run).
        let matched = matched("abab", "ab");
        assert_eq!(
            matched.indices,
            vec![0, 1],
            "the optimal alignment is the anchored one"
        );
        let (score, _) = brute_force_best("abab", "ab").expect("subsequence");
        assert_eq!(matched.score, score);
    }

    #[test]
    fn identical_inputs_align_identically() {
        let first = matched("app-shell.rs", "shell");
        let second = matched("app-shell.rs", "shell");
        assert_eq!(first, second, "the matcher is deterministic");
        // And the DP's tie-break keeps alignment choice stable across
        // equal-score alternatives.
        let tied = matched("xxaxxayxa", "aya");
        let tied_again = matched("xxaxxayxa", "aya");
        assert_eq!(tied, tied_again);
    }

    #[test]
    fn needle_characters_must_exist_with_enough_multiplicity() {
        // A query demanding three 'm's fails on a haystack with two.
        assert!(fuzzy_match("mmm", "mmmm").is_none());
        assert!(fuzzy_match("mmm", "mm").is_some());
        // ...and the length gate rejects needles longer than the
        // haystack before any table is built.
        assert!(fuzzy_match("ab", "abcdef").is_none());
    }

    #[test]
    fn highlighted_offsets_are_byte_boundaries_of_the_folded_match() {
        let haystack = "Schöne Grüße";
        let matched = matched(haystack, "sg");
        for index in &matched.indices {
            assert!(
                haystack.is_char_boundary(*index),
                "offset {index} is not a char boundary"
            );
        }
        // The alignment folds to the subsequence's own characters.
        let hay_chars: Vec<char> = haystack.chars().collect();
        let byte_offsets: Vec<usize> = haystack
            .char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(haystack.len()))
            .collect();
        // Each matched byte offset lands on a character whose folded
        // form is one of the query's folded characters.
        let query_chars: Vec<char> = "sg".chars().map(fold).collect();
        for &byte in &matched.indices {
            let char_position = byte_offsets
                .iter()
                .position(|&b| b == byte)
                .expect("byte offset is a char boundary");
            assert!(
                query_chars.contains(&fold(hay_chars[char_position])),
                "matched character {} folds outside the query",
                hay_chars[char_position]
            );
        }
    }
}
