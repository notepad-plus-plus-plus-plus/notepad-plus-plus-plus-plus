//! A minimal WASM highlighting example and cross-target parity harness.
//!
//! The same engine build runs in three places:
//!
//! - **Host** (`cargo run -p notepadrust-syntax --example wasm_highlight`):
//!   prints one `<lexer> <checksum>` line per catalogue lexer — the
//!   committed `expected.txt` (regenerate with the host run, see
//!   `tools/gen_wasm_corpus.py`).
//! - **WASM** (`cargo build -p notepadrust-syntax --no-default-features
//!   --target wasm32-unknown-unknown --example wasm_highlight`): the same
//!   computation exposed as C exports (`count`, `checksum_at`, `doc_len`)
//!   — run by `tools/wasm_harness.js`, which compares the wasm checksums
//!   against `expected.txt`.
//! - **Host parity test** (`tests/wasm_parity.rs`): asserts the host
//!   computation still equals `expected.txt`, so the harness table can
//!   never drift from the code.
//!
//! The corpus (one fixture per catalogue lexer, 139 documents) is
//! generated into `corpus.rs` by `tools/gen_wasm_corpus.py`. The
//! checksum covers styles, fold levels and per-line states after a
//! whole-file lex+fold with `fold=1` — so wasm-vs-host equality is
//! byte-level behavioural parity of the full pipeline, not just a
//! build check.
//!
//! The wasm side is dependency-free `no_std` + `alloc`: a small bump
//! allocator and a trap panic handler live in this file (the engine
//! crate itself stays `#![forbid(unsafe_code)]`; the unsafe here is
//! the example's own allocator glue).

#![cfg_attr(target_arch = "wasm32", no_main)]
#![cfg_attr(target_arch = "wasm32", no_std)]

mod corpus;

use notepadrust_syntax::document::Document;
use notepadrust_syntax::test_support::TestDocument;

/// FNV-1a over the bytes.
fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &b in bytes {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// Whole-file lex + fold of `doc` with `fold=1`, checksummed over
/// styles, fold levels and line states.
fn checksum(doc: &[u8], lexer_name: &str) -> u32 {
    let mut lexer = notepadrust_syntax::create_lexer(lexer_name)
        .unwrap_or_else(|| panic!("lexer {lexer_name} in catalogue"));
    lexer.property_set("fold", b"1");
    let mut host = TestDocument::new();
    host.set(doc);
    let len = host.length();
    lexer.lex(0, len, 0, &mut host);
    lexer.fold(0, len, 0, &mut host);

    let mut acc = fnv(&host.styles_text()[..len as usize]);
    let lines = host.line_from_position(len) as usize + 1;
    for line in 0..=lines {
        let level = host.get_level(line as isize);
        let state = host.get_line_state(line as isize);
        acc = fnv(&acc.to_le_bytes());
        acc ^= fnv(&level.to_le_bytes());
        acc = acc.wrapping_mul(0x0100_0193) ^ fnv(&state.to_le_bytes());
    }
    acc
}

// ------------------------------ host path ------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    for (name, doc) in corpus::DOCS {
        println!("{name} {:08x}", checksum(doc, name));
    }
}

// ------------------------------ wasm path ------------------------------

/// A dependency-free bump allocator: the example allocates strictly
/// forward (each lexer run builds fresh vectors and nothing is freed
/// before the bump runs out), so a static heap suffices.
#[cfg(target_arch = "wasm32")]
mod bump {
    use core::alloc::{GlobalAlloc, Layout};
    use core::sync::atomic::{AtomicUsize, Ordering};

    const HEAP_SIZE: usize = 16 * 1024 * 1024;
    static mut HEAP: [u8; HEAP_SIZE] = [0; HEAP_SIZE];

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    pub struct Bump;

    // Safety: `HEAP` never moves and each pointer handed out is a
    // unique range (the fetch_add reserves it exclusively); the example
    // never deallocates, so aliasing cannot occur.
    unsafe impl GlobalAlloc for Bump {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            unsafe {
                let align = layout.align().max(1);
                let mut base = NEXT.load(Ordering::Relaxed);
                loop {
                    let aligned = (base + align - 1) & !(align - 1);
                    let end = aligned + layout.size();
                    if end > HEAP_SIZE {
                        return core::ptr::null_mut();
                    }
                    match NEXT.compare_exchange_weak(
                        base,
                        end,
                        Ordering::Relaxed,
                        Ordering::Relaxed,
                    ) {
                        Ok(_) => return (&raw mut HEAP).cast::<u8>().add(aligned),
                        Err(b) => base = b,
                    }
                }
            }
        }

        unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {}
    }
}

#[cfg(target_arch = "wasm32")]
#[global_allocator]
static ALLOC: bump::Bump = bump::Bump;

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // Trap: the node harness reports an instantiation/run failure.
    core::arch::wasm32::unreachable()
}

/// Number of corpus entries.
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn count() -> u32 {
    corpus::DOCS.len() as u32
}

/// Length of corpus entry `i` (0 when out of range).
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn doc_len(index: u32) -> u32 {
    corpus::DOCS
        .get(index as usize)
        .map_or(0, |(_, doc)| doc.len() as u32)
}

/// Parity checksum of corpus entry `i` (0 when out of range).
#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn checksum_at(index: u32) -> u32 {
    match corpus::DOCS.get(index as usize) {
        Some((name, doc)) => checksum(doc, name),
        None => 0,
    }
}
