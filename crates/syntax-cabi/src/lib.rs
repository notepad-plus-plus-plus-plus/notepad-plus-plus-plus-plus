//! Lexilla.h compatible C ABI for the Rust lexer library.
//!
//! This crate produces the shared library hosts load as `Lexilla.dll`
//! (`liblexilla.so` on Unix). It exports the same entry points as the C++
//! Lexilla library and exposes each Rust lexer through an `ILexer5`-shaped
//! object whose first field points at a method table laid out in the
//! declaration order of Scintilla's `ILexer.h`, so C++ hosts call it through
//! their normal virtual dispatch.
//!
//! # Interface stability notes
//!
//! - The exported function set, names, calling convention (`stdcall` on
//!   32-bit Windows; the platform default elsewhere, which is what
//!   `LEXILLA_CALL` expands to) and the `ILexer5` method order mirror the
//!   bundled Lexilla 5.6.0 headers (`Lexilla.h`, Scintilla `ILexer.h`).
//!   `host/host_roundtrip.cxx` verifies this from a real C++ compiler's
//!   side (interface declarations transcribed from those headers) in CI,
//!   on Linux and on Windows with MSVC.
//! - The interface version constants — `lvRelease5 = 3` (returned by
//!   `Version()`) and `dvRelease4 = 2` (the `IDocument` release hosts
//!   implement) — were verified against the vendored Scintilla 5.7.0
//!   `ILexer.h` (`ILexer5::lvRelease5`, `IDocument::dvRelease4`).
//! - `GetLexerFactory` returns a working factory for every catalogue entry.
//!   Upstream returns the module's `fnFactory`, which is null for the
//!   `LexerSimple` based modules (`cpp`, `python`); hosts use `CreateLexer`
//!   today, so returning a usable factory is a documented, additive
//!   difference. The zero-argument factory thunks must cover the whole
//!   catalogue; `abi_tests::factory_for_every_entry` fails the build if the
//!   two drift apart, and `tools/gen_factory_thunks.py` regenerates the
//!   table.
//! - Strings returned through the ABI are NUL terminated and stored in a
//!   per-object return buffer, valid until the next call on the same lexer
//!   object that returns a string. This matches the observable behaviour of
//!   the reference implementation (see `LexerCPP::returnBuffer`).
//!
//! # Safety
//!
//! All unsafe code in this crate is confined to this file: raw pointer
//! handling for the C ABI boundary. Every `unsafe` block converts either a
//! host-owned pointer (documented per function) or an object created by
//! [`CreateLexer`] back into the Rust structures this crate controls.

// The crate is intentionally named `Lexilla` (not snake case) so the cdylib
// produces `Lexilla.dll` on Windows, the default Lexilla shared library name.
#![allow(non_snake_case)]

use std::ffi::{CStr, c_char, c_int, c_uint, c_void};

use notepadrust_syntax::document::{Document, SciPosition};
use notepadrust_syntax::lexer_module::Lexer5;

// ---------------------------------------------------------------------------
// Host document access
// ---------------------------------------------------------------------------

/// Method table of the host's C++ `IDocument`, in the declaration order of
/// Scintilla `ILexer.h`. Host objects carry a pointer to such a table in
/// their first member (the C++ vptr), so the adapter can dispatch through it.
#[repr(C)]
struct IDocumentVTable {
    version: unsafe extern "system" fn(*const c_void) -> c_int,
    set_error_status: unsafe extern "system" fn(*mut c_void, c_int),
    length: unsafe extern "system" fn(*const c_void) -> isize,
    get_char_range: unsafe extern "system" fn(*const c_void, *mut c_char, isize, isize),
    style_at: unsafe extern "system" fn(*const c_void, isize) -> c_char,
    line_from_position: unsafe extern "system" fn(*const c_void, isize) -> isize,
    line_start: unsafe extern "system" fn(*const c_void, isize) -> isize,
    get_level: unsafe extern "system" fn(*const c_void, isize) -> c_int,
    set_level: unsafe extern "system" fn(*mut c_void, isize, c_int) -> c_int,
    get_line_state: unsafe extern "system" fn(*const c_void, isize) -> c_int,
    set_line_state: unsafe extern "system" fn(*mut c_void, isize, c_int) -> c_int,
    start_styling: unsafe extern "system" fn(*mut c_void, isize),
    set_style_for: unsafe extern "system" fn(*mut c_void, isize, c_char) -> bool,
    set_styles: unsafe extern "system" fn(*mut c_void, isize, *const c_char) -> bool,
    decoration_set_current_indicator: unsafe extern "system" fn(*mut c_void, c_int),
    decoration_fill_range: unsafe extern "system" fn(*mut c_void, isize, c_int, isize),
    change_lexer_state: unsafe extern "system" fn(*mut c_void, isize, isize),
    code_page: unsafe extern "system" fn(*const c_void) -> c_int,
    is_dbcs_lead_byte: unsafe extern "system" fn(*const c_void, c_char) -> bool,
    buffer_pointer: unsafe extern "system" fn(*mut c_void) -> *const c_char,
    get_line_indentation: unsafe extern "system" fn(*mut c_void, isize) -> c_int,
    line_end: unsafe extern "system" fn(*const c_void, isize) -> isize,
    get_relative_position: unsafe extern "system" fn(*const c_void, isize, isize) -> isize,
    get_character_and_width: unsafe extern "system" fn(*const c_void, isize, *mut isize) -> c_int,
}

/// Adapter implementing the Rust [`Document`] trait over a raw host
/// `IDocument` pointer.
///
/// # Safety contract
///
/// `obj` must point at a live C++ object implementing `Scintilla::IDocument`
/// (Scintilla 5.x, method order as in `ILexer.h`) whose first member is its
/// C++ vptr. The pointer must stay valid for the duration of the `Lex`/`Fold`
/// call the adapter is passed to, exactly like the C++ reference contract.
struct HostDocument {
    obj: *mut c_void,
    vtable: *const IDocumentVTable,
}

impl HostDocument {
    /// Wrap a host document pointer.
    ///
    /// # Safety
    ///
    /// See the struct-level contract.
    unsafe fn wrap(obj: *mut c_void) -> Self {
        let vtable = unsafe { *(obj as *mut *const IDocumentVTable) };
        Self { obj, vtable }
    }
}

impl Document for HostDocument {
    fn version(&self) -> i32 {
        unsafe { ((*self.vtable).version)(self.obj) }
    }

    fn set_error_status(&mut self, status: i32) {
        unsafe { ((*self.vtable).set_error_status)(self.obj, status) }
    }

    fn length(&self) -> SciPosition {
        unsafe { ((*self.vtable).length)(self.obj) }
    }

    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition) {
        unsafe {
            ((*self.vtable).get_char_range)(
                self.obj,
                buffer.as_mut_ptr() as *mut c_char,
                position,
                buffer.len() as isize,
            );
        }
    }

    fn style_at(&self, position: SciPosition) -> u8 {
        unsafe { ((*self.vtable).style_at)(self.obj, position) as u8 }
    }

    fn line_from_position(&self, position: SciPosition) -> SciPosition {
        unsafe { ((*self.vtable).line_from_position)(self.obj, position) }
    }

    fn line_start(&self, line: SciPosition) -> SciPosition {
        unsafe { ((*self.vtable).line_start)(self.obj, line) }
    }

    fn line_end(&self, line: SciPosition) -> SciPosition {
        unsafe { ((*self.vtable).line_end)(self.obj, line) }
    }

    fn get_level(&self, line: SciPosition) -> i32 {
        unsafe { ((*self.vtable).get_level)(self.obj, line) }
    }

    fn set_level(&mut self, line: SciPosition, level: i32) -> i32 {
        unsafe { ((*self.vtable).set_level)(self.obj, line, level) }
    }

    fn get_line_state(&self, line: SciPosition) -> i32 {
        unsafe { ((*self.vtable).get_line_state)(self.obj, line) }
    }

    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        unsafe { ((*self.vtable).set_line_state)(self.obj, line, state) }
    }

    fn start_styling(&mut self, position: SciPosition) {
        unsafe { ((*self.vtable).start_styling)(self.obj, position) }
    }

    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool {
        unsafe { ((*self.vtable).set_style_for)(self.obj, length, style as c_char) }
    }

    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool {
        unsafe { ((*self.vtable).set_styles)(self.obj, length, styles.as_ptr() as *const c_char) }
    }

    fn decoration_set_current_indicator(&mut self, indicator: i32) {
        unsafe { ((*self.vtable).decoration_set_current_indicator)(self.obj, indicator) }
    }

    fn decoration_fill_range(
        &mut self,
        position: SciPosition,
        value: i32,
        fill_length: SciPosition,
    ) {
        unsafe { ((*self.vtable).decoration_fill_range)(self.obj, position, value, fill_length) }
    }

    fn change_lexer_state(&mut self, start: SciPosition, end: SciPosition) {
        unsafe { ((*self.vtable).change_lexer_state)(self.obj, start, end) }
    }

    fn code_page(&self) -> i32 {
        unsafe { ((*self.vtable).code_page)(self.obj) }
    }

    fn is_dbcs_lead_byte(&self, ch: u8) -> bool {
        unsafe { ((*self.vtable).is_dbcs_lead_byte)(self.obj, ch as c_char) }
    }

    fn get_line_indentation(&mut self, line: SciPosition) -> i32 {
        unsafe { ((*self.vtable).get_line_indentation)(self.obj, line) }
    }

    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        unsafe {
            ((*self.vtable).get_relative_position)(self.obj, position_start, character_offset)
        }
    }

    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        let width_ptr = width
            .map(|w| w as *mut SciPosition)
            .unwrap_or(std::ptr::null_mut());
        unsafe { ((*self.vtable).get_character_and_width)(self.obj, position, width_ptr) }
    }
}

// ---------------------------------------------------------------------------
// ILexer5 object
// ---------------------------------------------------------------------------

/// Return buffer holding the bytes of the most recent string result for a
/// lexer object; the pointer handed to C stays valid until the next string
/// return on the same object.
struct StringReturnBuffer {
    bytes: Vec<u8>,
}

impl StringReturnBuffer {
    fn new() -> Self {
        Self { bytes: vec![0] }
    }

    fn set(&mut self, value: &[u8]) -> *const c_char {
        self.bytes.clear();
        self.bytes.extend_from_slice(value);
        self.bytes.push(0);
        self.bytes.as_ptr() as *const c_char
    }
}

/// The C-visible lexer object: C++ vptr first (so hosts see a normal
/// polymorphic object), followed by the Rust state.
#[repr(C)]
struct CLexerObject {
    vptr: *const LexerObjectVTable,
    lexer: Box<dyn Lexer5>,
    strings: StringReturnBuffer,
}

impl CLexerObject {
    fn new(lexer: Box<dyn Lexer5>) -> Self {
        Self {
            vptr: &LEXER_OBJECT_VTABLE,
            lexer,
            strings: StringReturnBuffer::new(),
        }
    }

    /// Store a string result and hand out a stable NUL terminated pointer.
    fn return_string(&mut self, value: &[u8]) -> *const c_char {
        self.strings.set(value)
    }
}

/// Access the boxed lexer behind a raw object pointer.
///
/// # Safety
///
/// `obj` must be a live `*mut CLexerObject` created by this crate.
unsafe fn lexer_of<'a>(obj: *mut c_void) -> &'a mut CLexerObject {
    unsafe { &mut *(obj as *mut CLexerObject) }
}

/// Convert a C string to bytes (empty when null).
///
/// # Safety
///
/// `s` must be a valid NUL terminated string, or null.
unsafe fn c_bytes(s: *const c_char) -> &'static [u8] {
    if s.is_null() {
        return &[];
    }
    unsafe { CStr::from_ptr(s).to_bytes() }
}

// Method pointer types (kept short via type aliases).
type FnIntNoArgsMut = unsafe extern "system" fn(*mut c_void) -> c_int;
type FnRelease = unsafe extern "system" fn(*mut c_void);
type FnPropertyNames = unsafe extern "system" fn(*mut c_void) -> *const c_char;
type FnPropertyType = unsafe extern "system" fn(*mut c_void, *const c_char) -> c_int;
type FnDescribeProperty = unsafe extern "system" fn(*mut c_void, *const c_char) -> *const c_char;
type FnPropertySet = unsafe extern "system" fn(*mut c_void, *const c_char, *const c_char) -> isize;
type FnWordListSet = unsafe extern "system" fn(*mut c_void, c_int, *const c_char) -> isize;
type FnLex = unsafe extern "system" fn(*mut c_void, usize, isize, i32, *mut c_void);
type FnPrivateCall = unsafe extern "system" fn(*mut c_void, c_int, *mut c_void) -> *mut c_void;
type FnIntNoArgs = unsafe extern "system" fn(*mut c_void) -> c_int;
type FnAllocateSubStyles = unsafe extern "system" fn(*mut c_void, c_int, c_int) -> c_int;
type FnIntOneArg = unsafe extern "system" fn(*mut c_void, c_int) -> c_int;
type FnSetIdentifiers = unsafe extern "system" fn(*mut c_void, c_int, *const c_char);
type FnNameOfStyle = unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char;

/// Method table exposed through the object's vptr, in the exact declaration
/// order of `ILexer4` then `ILexer5` in Scintilla's `ILexer.h`.
#[repr(C)]
struct LexerObjectVTable {
    version: FnIntNoArgsMut,
    release: FnRelease,
    property_names: FnPropertyNames,
    property_type: FnPropertyType,
    describe_property: FnDescribeProperty,
    property_set: FnPropertySet,
    describe_word_list_sets: FnPropertyNames,
    word_list_set: FnWordListSet,
    lex: FnLex,
    fold: FnLex,
    private_call: FnPrivateCall,
    line_end_types_supported: FnIntNoArgs,
    allocate_sub_styles: FnAllocateSubStyles,
    sub_styles_start: FnIntOneArg,
    sub_styles_length: FnIntOneArg,
    style_from_sub_style: FnIntOneArg,
    primary_style_from_style: FnIntOneArg,
    free_sub_styles: FnRelease,
    set_identifiers: FnSetIdentifiers,
    distance_to_secondary_styles: FnIntNoArgs,
    get_sub_style_bases: FnPropertyNames,
    named_styles: FnIntNoArgs,
    name_of_style: FnNameOfStyle,
    tags_of_style: FnNameOfStyle,
    description_of_style: FnNameOfStyle,
    get_name: FnPropertyNames,
    get_identifier: FnIntNoArgs,
    property_get: FnDescribeProperty,
}

unsafe extern "system" fn thunk_version(_obj: *mut c_void) -> c_int {
    LV_RELEASE_5
}

unsafe extern "system" fn thunk_release(obj: *mut c_void) {
    unsafe {
        drop(Box::from_raw(obj as *mut CLexerObject));
    }
}

unsafe extern "system" fn thunk_property_names(obj: *mut c_void) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.property_names();
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_property_type(obj: *mut c_void, name: *const c_char) -> c_int {
    let key = String::from_utf8_lossy(unsafe { c_bytes(name) }).to_string();
    unsafe { lexer_of(obj) }.lexer.property_type(&key)
}

unsafe extern "system" fn thunk_describe_property(
    obj: *mut c_void,
    name: *const c_char,
) -> *const c_char {
    let key = String::from_utf8_lossy(unsafe { c_bytes(name) }).to_string();
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.describe_property(&key);
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_property_set(
    obj: *mut c_void,
    key: *const c_char,
    val: *const c_char,
) -> isize {
    let key_str = String::from_utf8_lossy(unsafe { c_bytes(key) }).to_string();
    unsafe { lexer_of(obj) }
        .lexer
        .property_set(&key_str, unsafe { c_bytes(val) })
}

unsafe extern "system" fn thunk_describe_word_list_sets(obj: *mut c_void) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.describe_word_list_sets();
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_word_list_set(
    obj: *mut c_void,
    n: c_int,
    wl: *const c_char,
) -> isize {
    unsafe { lexer_of(obj) }
        .lexer
        .word_list_set(n, unsafe { c_bytes(wl) })
}

unsafe extern "system" fn thunk_lex(
    obj: *mut c_void,
    start_pos: usize,
    length_doc: isize,
    init_style: i32,
    p_access: *mut c_void,
) {
    let mut host = unsafe { HostDocument::wrap(p_access) };
    unsafe { lexer_of(obj) }
        .lexer
        .lex(start_pos, length_doc, init_style, &mut host);
}

unsafe extern "system" fn thunk_fold(
    obj: *mut c_void,
    start_pos: usize,
    length_doc: isize,
    init_style: i32,
    p_access: *mut c_void,
) {
    let mut host = unsafe { HostDocument::wrap(p_access) };
    unsafe { lexer_of(obj) }
        .lexer
        .fold(start_pos, length_doc, init_style, &mut host);
}

unsafe extern "system" fn thunk_private_call(
    obj: *mut c_void,
    operation: c_int,
    pointer: *mut c_void,
) -> *mut c_void {
    let result = unsafe { lexer_of(obj) }
        .lexer
        .private_call(operation, pointer as usize);
    result as *mut c_void
}

unsafe extern "system" fn thunk_line_end_types_supported(obj: *mut c_void) -> c_int {
    unsafe { lexer_of(obj) }.lexer.line_end_types_supported()
}

unsafe extern "system" fn thunk_allocate_sub_styles(
    obj: *mut c_void,
    style_base: c_int,
    number_styles: c_int,
) -> c_int {
    unsafe { lexer_of(obj) }
        .lexer
        .allocate_sub_styles(style_base, number_styles)
}

unsafe extern "system" fn thunk_sub_styles_start(obj: *mut c_void, style_base: c_int) -> c_int {
    unsafe { lexer_of(obj) }.lexer.sub_styles_start(style_base)
}

unsafe extern "system" fn thunk_sub_styles_length(obj: *mut c_void, style_base: c_int) -> c_int {
    unsafe { lexer_of(obj) }.lexer.sub_styles_length(style_base)
}

unsafe extern "system" fn thunk_style_from_sub_style(obj: *mut c_void, sub_style: c_int) -> c_int {
    unsafe { lexer_of(obj) }
        .lexer
        .style_from_sub_style(sub_style)
}

unsafe extern "system" fn thunk_primary_style_from_style(obj: *mut c_void, style: c_int) -> c_int {
    unsafe { lexer_of(obj) }
        .lexer
        .primary_style_from_style(style)
}

unsafe extern "system" fn thunk_free_sub_styles(obj: *mut c_void) {
    unsafe { lexer_of(obj) }.lexer.free_sub_styles();
}

unsafe extern "system" fn thunk_set_identifiers(
    obj: *mut c_void,
    style: c_int,
    identifiers: *const c_char,
) {
    let ids = String::from_utf8_lossy(unsafe { c_bytes(identifiers) }).to_string();
    unsafe { lexer_of(obj) }.lexer.set_identifiers(style, &ids);
}

unsafe extern "system" fn thunk_distance_to_secondary_styles(obj: *mut c_void) -> c_int {
    unsafe { lexer_of(obj) }
        .lexer
        .distance_to_secondary_styles()
}

unsafe extern "system" fn thunk_get_sub_style_bases(obj: *mut c_void) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let bases = object.lexer.get_sub_style_bases();
    object.return_string(&bases)
}

unsafe extern "system" fn thunk_named_styles(obj: *mut c_void) -> c_int {
    unsafe { lexer_of(obj) }.lexer.named_styles()
}

unsafe extern "system" fn thunk_name_of_style(obj: *mut c_void, style: c_int) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.name_of_style(style);
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_tags_of_style(obj: *mut c_void, style: c_int) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.tags_of_style(style);
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_description_of_style(
    obj: *mut c_void,
    style: c_int,
) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.description_of_style(style);
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_get_name(obj: *mut c_void) -> *const c_char {
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.get_name();
    object.return_string(value.as_bytes())
}

unsafe extern "system" fn thunk_get_identifier(obj: *mut c_void) -> c_int {
    unsafe { lexer_of(obj) }.lexer.get_identifier()
}

unsafe extern "system" fn thunk_property_get(
    obj: *mut c_void,
    key: *const c_char,
) -> *const c_char {
    let key_str = String::from_utf8_lossy(unsafe { c_bytes(key) }).to_string();
    let object = unsafe { lexer_of(obj) };
    let value = object.lexer.property_get(&key_str);
    object.return_string(&value)
}

/// The static vtable handed to hosts.
static LEXER_OBJECT_VTABLE: LexerObjectVTable = LexerObjectVTable {
    version: thunk_version,
    release: thunk_release,
    property_names: thunk_property_names,
    property_type: thunk_property_type,
    describe_property: thunk_describe_property,
    property_set: thunk_property_set,
    describe_word_list_sets: thunk_describe_word_list_sets,
    word_list_set: thunk_word_list_set,
    lex: thunk_lex,
    fold: thunk_fold,
    private_call: thunk_private_call,
    line_end_types_supported: thunk_line_end_types_supported,
    allocate_sub_styles: thunk_allocate_sub_styles,
    sub_styles_start: thunk_sub_styles_start,
    sub_styles_length: thunk_sub_styles_length,
    style_from_sub_style: thunk_style_from_sub_style,
    primary_style_from_style: thunk_primary_style_from_style,
    free_sub_styles: thunk_free_sub_styles,
    set_identifiers: thunk_set_identifiers,
    distance_to_secondary_styles: thunk_distance_to_secondary_styles,
    get_sub_style_bases: thunk_get_sub_style_bases,
    named_styles: thunk_named_styles,
    name_of_style: thunk_name_of_style,
    tags_of_style: thunk_tags_of_style,
    description_of_style: thunk_description_of_style,
    get_name: thunk_get_name,
    get_identifier: thunk_get_identifier,
    property_get: thunk_property_get,
};

// ---------------------------------------------------------------------------
// Exported Lexilla entry points (Lexilla.h)
// ---------------------------------------------------------------------------

/// `LV_RELEASE_5` as reported by lexer objects.
const LV_RELEASE_5: i32 = 3;

/// Create a lexer instance by name (`CreateLexer`).
///
/// Returns null when `name` is unknown, mirroring the C++ library.
///
/// # Safety
///
/// `name` must be a valid NUL terminated string or null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CreateLexer(name: *const c_char) -> *mut c_void {
    let name_bytes = unsafe { c_bytes(name) };
    let name_str = String::from_utf8_lossy(name_bytes);
    match notepadrust_syntax::create_lexer(&name_str) {
        Some(lexer) => Box::into_raw(Box::new(CLexerObject::new(lexer))) as *mut c_void,
        None => std::ptr::null_mut(),
    }
}

/// Number of lexers in the catalogue (`GetLexerCount`).
///
/// Pinned to the frozen reference catalogue (`reference_count`): the
/// `extended` feature's first-party lexers grow the Rust API only —
/// the enumerable C ABI surface stays at the reference's 139, the
/// documented Phase 5 freeze decision, revisited only with an
/// additive ABI v2. Reachable-by-name first-party lexers stay
/// reachable through [`CreateLexer`] (additive, non-enumerating).
#[unsafe(no_mangle)]
pub extern "system" fn GetLexerCount() -> c_int {
    notepadrust_syntax::catalogue().reference_count() as c_int
}

/// Copy the name of lexer `index` into `name` (`GetLexerName`).
///
/// The buffer is only written when `buflength` is larger than the name
/// length, matching the reference behaviour exactly (`*name` is cleared
/// first).
///
/// # Safety
///
/// `name` must be writable for `buflength` bytes and must not be null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn GetLexerName(index: c_uint, name: *mut c_char, buflength: c_int) {
    // The freeze pin: indices at or past the reference catalogue have
    // no name over the C ABI, exactly like out-of-range indices — the
    // enumerable surface never widens under `extended`.
    let catalogue = notepadrust_syntax::catalogue();
    let lexer_name = if (index as usize) < catalogue.reference_count() {
        catalogue.name(index as usize)
    } else {
        ""
    };
    unsafe { *name = 0 };
    let name_len = lexer_name.len();
    if (buflength as usize) > name_len {
        let out = unsafe { std::slice::from_raw_parts_mut(name as *mut u8, buflength as usize) };
        out[..name_len].copy_from_slice(lexer_name.as_bytes());
        out[name_len] = 0;
    }
}

/// Factory entry point type (`LexerFactoryFunction`).
pub type LexerFactoryFunction = unsafe extern "system" fn() -> *mut c_void;

/// Create the lexer at catalogue `index` as a C object.
///
/// Same freeze pin: index-based creation serves the reference
/// catalogue only (the thunk table is generated from it); first-party
/// lexers are reachable by name through [`CreateLexer`].
unsafe extern "system" fn create_by_index(index: u32) -> *mut c_void {
    let catalogue = notepadrust_syntax::catalogue();
    if index as usize >= catalogue.reference_count() {
        return std::ptr::null_mut();
    }
    match catalogue.create(index as usize) {
        Some(lexer) => Box::into_raw(Box::new(CLexerObject::new(lexer))) as *mut c_void,
        None => std::ptr::null_mut(),
    }
}

/// Zero-argument factory thunks, one per catalogue entry. A C function
/// pointer cannot carry state, so each thunk bakes in its index; the table
/// below must stay in sync with the catalogue. `factory_for_every_entry`
/// in `abi_tests` enforces the sync: it fails the build the moment the
/// catalogue grows past the thunk list (which is how the 18-of-138 gap was
/// originally found). Regenerate both blocks with
/// `tools/gen_factory_thunks.py` when the catalogue changes.
macro_rules! factory_thunks {
    ($($name:ident = $index:literal),* $(,)?) => {
        $(unsafe extern "system" fn $name() -> *mut c_void {
            unsafe { create_by_index($index) }
        })*
    };
}

factory_thunks!(
    factory_0 = 0,
    factory_1 = 1,
    factory_2 = 2,
    factory_3 = 3,
    factory_4 = 4,
    factory_5 = 5,
    factory_6 = 6,
    factory_7 = 7,
    factory_8 = 8,
    factory_9 = 9,
    factory_10 = 10,
    factory_11 = 11,
    factory_12 = 12,
    factory_13 = 13,
    factory_14 = 14,
    factory_15 = 15,
    factory_16 = 16,
    factory_17 = 17,
    factory_18 = 18,
    factory_19 = 19,
    factory_20 = 20,
    factory_21 = 21,
    factory_22 = 22,
    factory_23 = 23,
    factory_24 = 24,
    factory_25 = 25,
    factory_26 = 26,
    factory_27 = 27,
    factory_28 = 28,
    factory_29 = 29,
    factory_30 = 30,
    factory_31 = 31,
    factory_32 = 32,
    factory_33 = 33,
    factory_34 = 34,
    factory_35 = 35,
    factory_36 = 36,
    factory_37 = 37,
    factory_38 = 38,
    factory_39 = 39,
    factory_40 = 40,
    factory_41 = 41,
    factory_42 = 42,
    factory_43 = 43,
    factory_44 = 44,
    factory_45 = 45,
    factory_46 = 46,
    factory_47 = 47,
    factory_48 = 48,
    factory_49 = 49,
    factory_50 = 50,
    factory_51 = 51,
    factory_52 = 52,
    factory_53 = 53,
    factory_54 = 54,
    factory_55 = 55,
    factory_56 = 56,
    factory_57 = 57,
    factory_58 = 58,
    factory_59 = 59,
    factory_60 = 60,
    factory_61 = 61,
    factory_62 = 62,
    factory_63 = 63,
    factory_64 = 64,
    factory_65 = 65,
    factory_66 = 66,
    factory_67 = 67,
    factory_68 = 68,
    factory_69 = 69,
    factory_70 = 70,
    factory_71 = 71,
    factory_72 = 72,
    factory_73 = 73,
    factory_74 = 74,
    factory_75 = 75,
    factory_76 = 76,
    factory_77 = 77,
    factory_78 = 78,
    factory_79 = 79,
    factory_80 = 80,
    factory_81 = 81,
    factory_82 = 82,
    factory_83 = 83,
    factory_84 = 84,
    factory_85 = 85,
    factory_86 = 86,
    factory_87 = 87,
    factory_88 = 88,
    factory_89 = 89,
    factory_90 = 90,
    factory_91 = 91,
    factory_92 = 92,
    factory_93 = 93,
    factory_94 = 94,
    factory_95 = 95,
    factory_96 = 96,
    factory_97 = 97,
    factory_98 = 98,
    factory_99 = 99,
    factory_100 = 100,
    factory_101 = 101,
    factory_102 = 102,
    factory_103 = 103,
    factory_104 = 104,
    factory_105 = 105,
    factory_106 = 106,
    factory_107 = 107,
    factory_108 = 108,
    factory_109 = 109,
    factory_110 = 110,
    factory_111 = 111,
    factory_112 = 112,
    factory_113 = 113,
    factory_114 = 114,
    factory_115 = 115,
    factory_116 = 116,
    factory_117 = 117,
    factory_118 = 118,
    factory_119 = 119,
    factory_120 = 120,
    factory_121 = 121,
    factory_122 = 122,
    factory_123 = 123,
    factory_124 = 124,
    factory_125 = 125,
    factory_126 = 126,
    factory_127 = 127,
    factory_128 = 128,
    factory_129 = 129,
    factory_130 = 130,
    factory_131 = 131,
    factory_132 = 132,
    factory_133 = 133,
    factory_134 = 134,
    factory_135 = 135,
    factory_136 = 136,
    factory_137 = 137,
    factory_138 = 138,
);

/// Create a factory function for the lexer at `index` (`GetLexerFactory`).
///
/// Unlike the C++ library (whose module tables carry a null factory for the
/// `LexerSimple` based lexers), every catalogue entry gets a working factory;
/// hosts use `CreateLexer` today, so this is a documented, additive
/// difference.
#[unsafe(no_mangle)]
pub extern "system" fn GetLexerFactory(index: c_uint) -> Option<LexerFactoryFunction> {
    const THUNKS: [LexerFactoryFunction; 139] = [
        factory_0,
        factory_1,
        factory_2,
        factory_3,
        factory_4,
        factory_5,
        factory_6,
        factory_7,
        factory_8,
        factory_9,
        factory_10,
        factory_11,
        factory_12,
        factory_13,
        factory_14,
        factory_15,
        factory_16,
        factory_17,
        factory_18,
        factory_19,
        factory_20,
        factory_21,
        factory_22,
        factory_23,
        factory_24,
        factory_25,
        factory_26,
        factory_27,
        factory_28,
        factory_29,
        factory_30,
        factory_31,
        factory_32,
        factory_33,
        factory_34,
        factory_35,
        factory_36,
        factory_37,
        factory_38,
        factory_39,
        factory_40,
        factory_41,
        factory_42,
        factory_43,
        factory_44,
        factory_45,
        factory_46,
        factory_47,
        factory_48,
        factory_49,
        factory_50,
        factory_51,
        factory_52,
        factory_53,
        factory_54,
        factory_55,
        factory_56,
        factory_57,
        factory_58,
        factory_59,
        factory_60,
        factory_61,
        factory_62,
        factory_63,
        factory_64,
        factory_65,
        factory_66,
        factory_67,
        factory_68,
        factory_69,
        factory_70,
        factory_71,
        factory_72,
        factory_73,
        factory_74,
        factory_75,
        factory_76,
        factory_77,
        factory_78,
        factory_79,
        factory_80,
        factory_81,
        factory_82,
        factory_83,
        factory_84,
        factory_85,
        factory_86,
        factory_87,
        factory_88,
        factory_89,
        factory_90,
        factory_91,
        factory_92,
        factory_93,
        factory_94,
        factory_95,
        factory_96,
        factory_97,
        factory_98,
        factory_99,
        factory_100,
        factory_101,
        factory_102,
        factory_103,
        factory_104,
        factory_105,
        factory_106,
        factory_107,
        factory_108,
        factory_109,
        factory_110,
        factory_111,
        factory_112,
        factory_113,
        factory_114,
        factory_115,
        factory_116,
        factory_117,
        factory_118,
        factory_119,
        factory_120,
        factory_121,
        factory_122,
        factory_123,
        factory_124,
        factory_125,
        factory_126,
        factory_127,
        factory_128,
        factory_129,
        factory_130,
        factory_131,
        factory_132,
        factory_133,
        factory_134,
        factory_135,
        factory_136,
        factory_137,
        factory_138,
    ];
    // The freeze pin: the thunk table covers the frozen reference
    // catalogue and never grows with `extended` (regenerating it for
    // feature-dependent sizes would make the .so surface depend on
    // build flags — the documented reason the enumerable ABI is
    // frozen instead).
    if (index as usize) < notepadrust_syntax::catalogue().reference_count() {
        THUNKS.get(index as usize).copied()
    } else {
        None
    }
}

/// Name of the lexer with `SCLEX_*` identifier `identifier`
/// (`LexerNameFromID`), or null when unknown.
///
/// The reference returns a pointer into its static module tables; here the
/// name is copied into a library owned NUL terminated buffer that stays
/// valid until the next `LexerNameFromID` call.
#[unsafe(no_mangle)]
pub extern "system" fn LexerNameFromID(identifier: c_int) -> *const c_char {
    static NAME_BUFFER: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    match notepadrust_syntax::lexer_name_from_id(identifier) {
        Some(name) => {
            let mut buffer = NAME_BUFFER.lock().expect("name buffer");
            buffer.clear();
            buffer.extend_from_slice(name.as_bytes());
            buffer.push(0);
            buffer.as_ptr() as *const c_char
        }
        None => std::ptr::null(),
    }
}

/// Library wide property names (`GetLibraryPropertyNames`): the reference
/// library defines none and returns an empty string.
#[unsafe(no_mangle)]
pub extern "system" fn GetLibraryPropertyNames() -> *const c_char {
    c"".as_ptr()
}

/// Set a library wide property (`SetLibraryProperty`): no-op like the
/// reference library.
///
/// # Safety
///
/// `key` and `value` must be valid NUL terminated strings or null.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SetLibraryProperty(_key: *const c_char, _value: *const c_char) {
    // Null implementation, as upstream.
}

/// Default namespace of the library (`GetNameSpace`).
#[unsafe(no_mangle)]
pub extern "system" fn GetNameSpace() -> *const c_char {
    c"lexilla".as_ptr()
}

/// Release a lexer object obtained from [`CreateLexer`] or a factory. Hosts
/// normally call the `Release` vtable slot; this mirrors it as a plain
/// symbol for static users.
///
/// # Safety
///
/// `lexer` must be a pointer returned by this library and must not have been
/// released before.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn ReleaseLexer(lexer: *mut c_void) {
    if lexer.is_null() {
        return;
    }
    unsafe {
        drop(Box::from_raw(lexer as *mut CLexerObject));
    }
}

#[cfg(test)]
mod abi_tests;
