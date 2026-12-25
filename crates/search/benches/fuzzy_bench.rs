//! Fuzzy ranking benchmarks over realistically sized candidate sets,
//! stable Rust, no external dependencies (`harness = false`; run with
//! `cargo bench -p npp-search`). The harness prints a measurement
//! table; it never fails a build.
//!
//! Timing method: one warmup run, then the median of three measured
//! runs. The candidate corpus is deterministic (a fixed LCG), so runs
//! are comparable across commits and machines only when the machine is
//! otherwise idle.
//!
//! The candidate sets mirror the switcher's real inputs: a few hundred
//! open-document labels, a few thousand recent-file paths, and a
//! synthetic 20,000-entry corpus as the upper end of a large session.
//! Queries span the shapes users actually type: prefixes, acronyms,
//! interior fragments, and full words.

use std::time::Instant;

use npp_search::fuzzy::{RankItem, fuzzy_match, rank};

/// Deterministic small LCG so the corpus never depends on the rand crate.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }
}

const NAME_PARTS: &[&str] = &[
    "main",
    "app",
    "shell",
    "editor",
    "document",
    "buffer",
    "search",
    "settings",
    "watcher",
    "session",
    "theme",
    "menu",
    "tab",
    "panel",
    "git",
    "status",
    "diff",
    "hunk",
    "clone",
    "fuzzy",
    "rank",
    "bench",
    "core",
    "syntax",
    "highlight",
    "fold",
    "wrap",
    "scroll",
    "caret",
    "selection",
    "bookmark",
    "macro",
    "plugin",
    "bridge",
    "update",
    "installer",
    "encoding",
];

/// Builds `count` deterministic candidate entries shaped like real
/// files: a CamelCase or snake_case label plus a plausible path.
fn build_corpus(count: usize) -> Vec<RankItem> {
    let mut lcg = Lcg(0x5eed_1234_abcd_ef01);
    let mut items = Vec::with_capacity(count);
    for index in 0..count {
        let camel = format!(
            "{}{}",
            NAME_PARTS[lcg.next() as usize % NAME_PARTS.len()],
            NAME_PARTS[lcg.next() as usize % NAME_PARTS.len()]
                .chars()
                .enumerate()
                .map(|(position, c)| if position == 0 {
                    c.to_ascii_uppercase()
                } else {
                    c
                })
                .collect::<String>()
        );
        let snake = format!(
            "{}_{}.rs",
            NAME_PARTS[lcg.next() as usize % NAME_PARTS.len()],
            NAME_PARTS[lcg.next() as usize % NAME_PARTS.len()]
        );
        let directory = (lcg.next() % 4) + 2;
        let mut path = String::from("/home/user/project");
        for _ in 0..directory {
            path.push('/');
            path.push_str(NAME_PARTS[lcg.next() as usize % NAME_PARTS.len()]);
        }
        path.push('/');
        // The label alternates between the camel and snake shapes so
        // both boundary kinds are exercised.
        let name = if index % 2 == 0 { camel } else { snake };
        path.push_str(&name);
        items.push(RankItem {
            name,
            description: path,
            recency: index % 16,
        });
    }
    items
}

fn measure(label: &str, mut run: impl FnMut()) {
    // One warmup, then the median of three.
    (run)();
    let mut samples: Vec<u128> = Vec::with_capacity(3);
    for _ in 0..3 {
        let start = Instant::now();
        run();
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    println!(
        "{:<52} median {:>9} µs  (samples {} µs)",
        label,
        samples[1],
        samples
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn main() {
    println!("fuzzy ranking benchmarks (median of 3, deterministic corpus)\n");

    // Single-pair matching on long paths — the per-candidate cost the
    // ranker pays per item per field.
    let long_path = "/home/user/project/crates/app/src/editor/shell/document_buffer.rs";
    measure("fuzzy_match: 70-char path, query \"doc\"", || {
        for _ in 0..10_000 {
            let _ = fuzzy_match(long_path, "doc");
        }
    });
    measure("fuzzy_match: 70-char path, query \"shl\"", || {
        for _ in 0..10_000 {
            let _ = fuzzy_match(long_path, "shl");
        }
    });
    measure("fuzzy_match: 70-char path, non-match \"zzq\"", || {
        for _ in 0..10_000 {
            let _ = fuzzy_match(long_path, "zzq");
        }
    });

    // Ranking over the realistic switcher corpora.
    for count in [256usize, 2_000, 20_000] {
        let corpus = build_corpus(count);
        let queries = ["ap", "shl", "docbuf", "srng", "git"];
        for query in queries {
            let owned = query.to_string();
            measure(
                &format!("rank: {count} candidates, query {query:?}"),
                || {
                    let _ = rank(&corpus, &owned);
                },
            );
        }
    }

    // Worst case: a query whose characters are everywhere, so early
    // rejection cannot prune and every candidate reaches the DP.
    let corpus = build_corpus(20_000);
    measure(
        "rank: 20,000 candidates, query \"eeee\" (worst case)",
        || {
            let _ = rank(&corpus, "eeee");
        },
    );
}
