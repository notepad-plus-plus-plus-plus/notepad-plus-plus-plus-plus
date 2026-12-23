//! The parsing engine, ported from the reference's
//! `functionParser.cpp`.
//!
//! Ported pieces and their sources:
//!
//! * `comment_zones` — `FunctionParser::getCommentZones`
//! * `invert_zones` — `FunctionParser::getInvertZones`
//! * `body_close_pos` — `FunctionZoneParser::getBodyClosePos`
//! * `parse_unit` — `FunctionParser::funcParse`
//! * `sub_level` — `FunctionParser::parseSubLevel`
//! * `parse_zone` — `FunctionZoneParser::classParse`
//! * the mix path — `FunctionMixParser::parse`
//!
//! One behavioural difference is deliberate: the reference computes
//! its zones on inclusive positions from Scintilla's target API and
//! stitches gaps with ±1 corrections; this port works on half-open
//! byte ranges (`start..end`), the offset model the editor uses, so
//! the stitching corrections disappear.
//!
//! The result type lives here so the module owns the whole walk; the
//! crate re-exports it.

use fancy_regex::Regex;

use crate::{ClassRange, FunctionPattern, RuleSet};

/// A half-open byte range `[start, end)` inside the document.
type Zone = (usize, usize);

/// The parse outcome the application layer consumes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FunctionListResult {
    /// The parse ran; the entries are ready to show.
    Entries(Vec<crate::FunctionEntry>),
    /// The language has no rule set (the reference's absent parser).
    NoParser,
    /// The document is larger than the parse cap and was skipped.
    TooLarge,
}

/// The whole-document walk for one rule set.
pub(crate) fn parse(rules: &RuleSet, text: &str) -> Vec<crate::FunctionEntry> {
    let doc = (0, text.len());
    let comment = comment_zones(&rules.comment, text);
    let mut found = Vec::new();
    if let Some(class) = rules.class_range.as_ref()
        && rules.unit.is_some()
    {
        // The mix parser: classes first (recursing one more level for
        // nested classes, like the reference), then unit functions on
        // every unscanned zone with the comment filter.
        //
        // The nested level starts one byte into the zone: the
        // reference's `python.xml` classRange mainExpr carries a `\K`
        // (the stored match start lands *after* the class keyword), so
        // its second-level scan can never re-match the outer class and
        // lists each method once. `cpp.xml` and `javascript.js.xml` have
        // no `\K` there and genuinely re-append every class method in
        // the second level; a panel that lists each method twice is a
        // defect, not a behaviour to preserve, so this port starts the
        // nested scan inside the class keyword for every language.
        let mut scanned = Vec::new();
        parse_zone(class, text, doc, &comment, &mut found, &mut scanned);
        for zone in scanned.clone() {
            let mut nested = Vec::new();
            parse_zone(
                class,
                text,
                (zone.0 + 1, zone.1),
                &comment,
                &mut found,
                &mut nested,
            );
        }
        for zone in invert_zones(&scanned, text.len()) {
            if let Some(unit) = rules.unit.as_ref() {
                parse_unit(unit, text, zone, Some(&comment), None, &mut found);
            }
        }
    } else if let Some(class) = rules.class_range.as_ref() {
        // The zone parser: classes with their methods only.
        let mut scanned = Vec::new();
        parse_zone(class, text, doc, &comment, &mut found, &mut scanned);
    } else if let Some(unit) = rules.unit.as_ref() {
        // The unit parser: functions over the non-comment zones.
        for zone in invert_zones(&comment, text.len()) {
            parse_unit(unit, text, zone, None, None, &mut found);
        }
    }
    found.sort_by_key(|entry| entry.position);
    found
}

/// Every match of `comment` as a zone — `getCommentZones`.
fn comment_zones(comment: &Regex, text: &str) -> Vec<Zone> {
    comment
        .find_iter(text)
        .map(|found| {
            let found = found.expect("the comment pattern cannot fail");
            (found.start(), found.end())
        })
        .collect()
}

/// The complement of `source` over `[0, end)` — `getInvertZones`,
/// without the reference's inclusive-position ±1 stitching.
fn invert_zones(source: &[Zone], end: usize) -> Vec<Zone> {
    let mut dest = Vec::new();
    let mut cursor = 0;
    for &(start, stop) in source {
        if start > cursor {
            dest.push((cursor, start));
        }
        cursor = stop.max(cursor);
    }
    if cursor < end {
        dest.push((cursor, end));
    }
    dest
}

/// Whether `pos` falls inside any zone — `isInZones`.
fn in_zones(pos: usize, zones: &[Zone]) -> bool {
    zones
        .iter()
        .any(|&(start, stop)| pos >= start && pos < stop)
}

/// Walks the `open_close` alternation from `begin` and returns the end
/// of the symbol that closes the first unmatched `open` —
/// `getBodyClosePos`. Matches inside comment zones do not count, so a
/// brace in a comment or a string cannot extend a class body.
fn body_close_pos(
    open: &Regex,
    open_close: &Regex,
    text: &str,
    begin: usize,
    comments: &[Zone],
) -> usize {
    let end = text.len();
    let mut depth: u32 = 1;
    let mut search_from = begin;
    while let Some(found) = open_close
        .find_from_pos(text, search_from)
        .expect("the body pattern cannot fail")
    {
        let (start, stop) = (found.start(), found.end());
        if in_zones(start, comments) {
            search_from = stop;
            continue;
        }
        if open
            .is_match(found.as_str())
            .expect("the open pattern cannot fail")
        {
            depth += 1;
        } else {
            depth -= 1;
            if depth == 0 {
                return stop;
            }
        }
        search_from = stop;
    }
    end
}

/// Finds functions in `[begin, end)` — `funcParse`. `class_name` is the
/// enclosing class from a zone parse (`classStructName`); the comment
/// filter is the `commentZones` argument the reference passes only
/// inside zones.
fn parse_unit(
    pattern: &FunctionPattern,
    text: &str,
    (begin, end): Zone,
    comments: Option<&[Zone]>,
    class_name: Option<&str>,
    found: &mut Vec<crate::FunctionEntry>,
) {
    if begin >= end {
        return;
    }
    let comments = comments.unwrap_or(&[]);
    let mut search_from = begin;
    while let Some(whole) = pattern
        .main
        .find_from_pos(text, search_from)
        .expect("the unit pattern cannot fail")
    {
        if whole.end() > end {
            break;
        }
        let (name, position) = sub_level(&pattern.name, text, (whole.start(), whole.end()))
            .unwrap_or_else(|| (whole.as_str().trim().to_owned(), whole.start()));
        // The reference blocks keyword statements with a negative
        // look-ahead and rescans; the same declarator word is rejected
        // here, and the scan resumes inside the statement's body.
        if pattern
            .reject
            .iter()
            .any(|keyword| first_word(&name) == *keyword)
        {
            search_from = whole.end();
            if search_from >= end {
                break;
            }
            continue;
        }
        let class = if let Some(class_name) = class_name {
            Some(class_name.to_owned())
        } else if !pattern.class.is_empty() {
            sub_level(&pattern.class, text, (whole.start(), whole.end())).map(|(class, _)| class)
        } else {
            None
        };
        if (!name.is_empty() || class.is_some()) && !in_zones(position, comments) {
            found.push(crate::FunctionEntry {
                name,
                class,
                position,
            });
        }
        search_from = whole.end();
        if search_from >= end {
            break;
        }
    }
}

/// The first identifier of a display name (with any destructor `~`
/// dropped), for the keyword rejection. Names like `forEach` and
/// `if_else` keep their full first word and are not rejected, exactly
/// like the reference's look-ahead, which required `\s*\(` right
/// after the keyword.
fn first_word(name: &str) -> &str {
    let name = name.trim_start_matches('~');
    let end = name
        .char_indices()
        .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_' || *ch == '$'))
        .map(|(index, _)| index)
        .unwrap_or(name.len());
    &name[..end]
}

/// Narrows `(start, end)` through the `exprs` chain — `parseSubLevel`:
/// each expression searches within the previous match, and the last
/// one's match is the result, with its position kept absolute.
fn sub_level(exprs: &[Regex], text: &str, (start, end): Zone) -> Option<(String, usize)> {
    let mut range = (start, end);
    for expr in exprs {
        let haystack = text.get(range.0..range.1)?;
        let found = expr
            .find(haystack)
            .expect("the sub-level pattern cannot fail")?;
        range = (range.0 + found.start(), range.0 + found.end());
    }
    let matched = text.get(range.0..range.1)?;
    Some((matched.trim().to_owned(), range.0))
}

/// Finds classes in `[begin, end)` and their methods inside each body —
/// `classParse`. `scanned` collects the zones so the mix parser can
/// exclude them from the unit pass.
fn parse_zone(
    class: &ClassRange,
    text: &str,
    (begin, end): Zone,
    comments: &[Zone],
    found: &mut Vec<crate::FunctionEntry>,
    scanned: &mut Vec<Zone>,
) {
    if begin >= end {
        return;
    }
    let mut search_from = begin;
    while let Some(whole) = class
        .main
        .find_from_pos(text, search_from)
        .expect("the class pattern cannot fail")
    {
        if whole.end() > end {
            break;
        }
        let (group, _) =
            sub_level(&class.name, text, (whole.start(), whole.end())).unwrap_or_default();
        let mut zone_end = whole.end();
        if class.braces {
            zone_end = body_close_pos(&class.open, &class.open_close, text, zone_end, comments);
        }
        zone_end = zone_end.min(end);
        let zone = (whole.start(), zone_end);
        if !in_zones(whole.start(), comments) {
            parse_unit(
                &class.function,
                text,
                zone,
                Some(comments),
                Some(&group),
                found,
            );
            scanned.push(zone);
        }
        search_from = zone_end;
        if search_from >= end {
            break;
        }
    }
}
