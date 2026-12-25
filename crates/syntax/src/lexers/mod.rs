//! Language lexers.

/// Current token for keyword classification under the active mode's
/// capacity semantics (used at the reference's fixed-size word-buffer
/// sites, e.g. `char cur[100]; sc.GetCurrent(cur, sizeof(cur))`).
///
/// Classic mode truncates to `cap - 1` bytes exactly like the reference's
/// `GetCurrent`/`GetCurrentLowered` with a `cap`-byte buffer (observable
/// whenever a truncation prefix of a long token matches a keyword —
/// pinned byte-exact by the `*_word_buffer_boundary` fixtures); refined
/// mode removes the capacity limit and grows instead. `$refined` is a
/// bool expression (lexers pass `self.mode == Mode::Refined`).
/// `$transform` is either `None` or `Lower`
/// ([`crate::style_context::Transform`]).
macro_rules! classified_token {
    ($sc:expr, $refined:expr, $cap:literal, $transform:ident) => {{
        if $refined {
            $sc.get_current_string($crate::style_context::Transform::$transform)
        } else {
            let mut buf = [0u8; $cap];
            $sc.get_current_typed(&mut buf, $crate::style_context::Transform::$transform);
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            buf[..end].to_vec()
        }
    }};
}

pub mod a68k;
pub mod abaqus;
pub mod ada;
pub mod apdl;
pub mod asciidoc;
pub mod asm;
pub mod asn1;
pub mod asy;
pub mod au3;
pub mod ave;
pub mod avs;
pub mod baan;
pub mod bash;
pub mod basic;
pub mod batch;
pub mod bibtex;
pub mod bullant;
pub mod caml;
pub mod cil;
pub mod clw;
pub mod cmake;
pub mod cobol;
pub mod coffeescript;
pub mod conf;
pub mod cpp;
pub mod csound;
pub mod css;
pub mod d;
pub mod dart;
pub mod dataflex;
pub mod diff;

pub mod dmap;
pub mod dmis;
/// First-party lexers beyond the reference catalogue (Phase 5).
#[cfg(feature = "extended")]
pub mod dockerfile;
pub mod ecl;
pub mod edifact;
pub mod eiffel;
pub mod erlang;
pub mod errorlist;
pub mod escript;
pub mod escseq;
pub mod flagship;
pub mod forth;
pub mod fortran;
pub mod fsharp;
pub mod gap;
pub mod gdscript;
pub mod groovy;
pub mod gui4cli;
pub mod haskell;
/// First-party lexer beyond the reference catalogue (Phase 5).
#[cfg(feature = "extended")]
pub mod hcl;
pub mod hex;
pub mod hollywood;
pub mod html;
pub mod indent;
pub mod inno;
pub mod json;
pub mod julia;
pub mod kix;
pub mod kotlin;
pub mod kvirc;
pub mod latex;
pub mod lisp;
pub mod lout;
pub mod lua;
pub mod magik;
pub mod makefile;
pub mod markdown;
pub mod matlab;
pub mod maxima;
pub mod metapost;
pub mod mmixal;
pub mod modula;
pub mod mssql;
pub mod mysql;
pub mod nim;
pub mod nimrod;
pub mod nix;
pub mod nncrontab;
pub mod nsis;
pub mod null;
pub mod opal;
pub mod oscript;
pub mod pascal;
pub mod pb;
pub mod perl;
pub mod plm;
pub mod po;
pub mod pov;
pub mod powerpro;
pub mod powershell;
pub mod progress;
pub mod props;
pub mod ps;
pub mod python;
pub mod r;
pub mod raku;
pub mod rebol;
pub mod registry;
pub mod ruby;
pub mod rust;
pub mod sas;
pub mod scriptol;
pub(crate) mod shared;
pub mod sinex;
pub mod smalltalk;
pub mod sml;
pub mod sorcus;
pub mod specman;
pub mod spice;
pub mod sql;
pub mod stata;
pub mod sttxt;
pub mod swift;
pub mod tacl;
pub mod tads3;
pub mod tal;
pub mod tcl;
pub mod tcmd;
pub mod tex;
pub mod toml;
pub mod troff;
pub mod txt2tags;
pub mod vb;
pub mod verilog;
pub mod vhdl;
pub mod visualprolog;
pub mod x12;
pub mod yaml;
pub mod zig;
