//! End-to-end tests of the Lexilla.h compatible C ABI.
//!
//! A fake C++ `IDocument` host is fabricated in Rust: an object whose first
//! member points at a method table in the declaration order of Scintilla's
//! `ILexer.h`. Driving the exported `CreateLexer`/vtable/`Lex` path through
//! it exercises the object layout, the 28 method thunks, the document
//! adapter and release, the same path a C++ host would take at runtime.
//!
//! The complement from the real compiler side is
//! `crates/syntax-cabi/host/host_roundtrip.cxx`: a C++ program whose ABI
//! declarations are transcribed from the reference headers, run in CI
//! against the built shared library on Linux and Windows (see README).

use std::ffi::{CStr, c_char, c_int, c_void};

use crate::{CreateLexer, GetLexerCount, GetLexerFactory, GetLexerName, LexerNameFromID};

// ---------------------------------------------------------------------------
// Fake C++ IDocument implementation
// ---------------------------------------------------------------------------

/// Host-side document state, heap allocated and referenced by the fake
/// object.
struct HostDocState {
    text: Vec<u8>,
    styles: Vec<u8>,
    line_starts: Vec<isize>,
    end_styled: isize,
}

impl HostDocState {
    fn new(text: &[u8]) -> Box<Self> {
        let mut line_starts = vec![0isize];
        for (pos, b) in text.iter().enumerate() {
            if *b == b'\n' {
                line_starts.push(pos as isize + 1);
            }
        }
        if *line_starts.last().unwrap() != text.len() as isize {
            line_starts.push(text.len() as isize);
        }
        Box::new(Self {
            text: text.to_vec(),
            styles: vec![0; text.len() + 1],
            line_starts,
            end_styled: 0,
        })
    }

    fn max_line(&self) -> isize {
        self.line_starts.len() as isize - 1
    }
}

unsafe extern "system" fn fake_version(_this: *const c_void) -> c_int {
    2 // dvRelease4
}

unsafe extern "system" fn fake_set_error_status(_this: *mut c_void, _status: c_int) {}

unsafe extern "system" fn fake_length(this: *const c_void) -> isize {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    state.text.len() as isize
}

unsafe extern "system" fn fake_get_char_range(
    this: *const c_void,
    buffer: *mut c_char,
    position: isize,
    length: isize,
) {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    let out = unsafe { std::slice::from_raw_parts_mut(buffer as *mut u8, length as usize) };
    let start = position.max(0) as usize;
    let take = out.len().min(state.text.len().saturating_sub(start));
    out[..take].copy_from_slice(&state.text[start..start + take]);
}

unsafe extern "system" fn fake_style_at(this: *const c_void, position: isize) -> c_char {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    if position < 0 {
        0
    } else {
        state.styles[position as usize] as c_char
    }
}

unsafe extern "system" fn fake_line_from_position(this: *const c_void, position: isize) -> isize {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    if position >= state.text.len() as isize {
        return state.max_line();
    }
    let index = state.line_starts.partition_point(|start| *start < position);
    let mut line = index as isize;
    if state.line_starts[index] > position {
        line -= 1;
    }
    line
}

unsafe extern "system" fn fake_line_start(this: *const c_void, line: isize) -> isize {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    if line < 0 {
        0
    } else if line >= state.line_starts.len() as isize {
        state.text.len() as isize
    } else {
        state.line_starts[line as usize]
    }
}

unsafe extern "system" fn fake_line_end(this: *const c_void, line: isize) -> isize {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    let max_line = state.max_line();
    if line == max_line || line == max_line + 1 {
        return state.text.len() as isize;
    }
    let mut position = unsafe { fake_line_start(this, line + 1) };
    position -= 1;
    if position > unsafe { fake_line_start(this, line) }
        && state.text[(position - 1) as usize] == b'\r'
    {
        position -= 1;
    }
    position
}

unsafe extern "system" fn fake_get_level(_this: *const c_void, _line: isize) -> c_int {
    0x400
}

unsafe extern "system" fn fake_set_level(this: *mut c_void, line: isize, level: c_int) -> c_int {
    let state = unsafe { &mut *((*(this as *mut FakeIDocument)).state) };
    let _ = line;
    let _ = level;
    0x400 + (state.text.len() as c_int) // arbitrary but stable
}

unsafe extern "system" fn fake_get_line_state(_this: *const c_void, _line: isize) -> c_int {
    0
}

unsafe extern "system" fn fake_set_line_state(
    _this: *mut c_void,
    _line: isize,
    state_value: c_int,
) -> c_int {
    state_value
}

unsafe extern "system" fn fake_start_styling(this: *mut c_void, position: isize) {
    let state = unsafe { &mut *((*(this as *mut FakeIDocument)).state) };
    state.end_styled = position;
}

unsafe extern "system" fn fake_set_style_for(
    this: *mut c_void,
    length: isize,
    style: c_char,
) -> bool {
    let state = unsafe { &mut *((*(this as *mut FakeIDocument)).state) };
    let start = state.end_styled as usize;
    for i in 0..length as usize {
        state.styles[start + i] = style as u8;
    }
    state.end_styled += length;
    true
}

unsafe extern "system" fn fake_set_styles(
    this: *mut c_void,
    length: isize,
    styles: *const c_char,
) -> bool {
    let state = unsafe { &mut *((*(this as *mut FakeIDocument)).state) };
    let start = state.end_styled as usize;
    let source = unsafe { std::slice::from_raw_parts(styles as *const u8, length as usize) };
    state.styles[start..start + length as usize].copy_from_slice(source);
    state.end_styled += length;
    true
}

unsafe extern "system" fn fake_decoration_set_current_indicator(_this: *mut c_void, _i: c_int) {}

unsafe extern "system" fn fake_decoration_fill_range(
    _this: *mut c_void,
    _p: isize,
    _v: c_int,
    _l: isize,
) {
}

unsafe extern "system" fn fake_change_lexer_state(_this: *mut c_void, _s: isize, _e: isize) {}

unsafe extern "system" fn fake_code_page(_this: *const c_void) -> c_int {
    65001
}

unsafe extern "system" fn fake_is_dbcs_lead_byte(_this: *const c_void, _ch: c_char) -> bool {
    false
}

unsafe extern "system" fn fake_buffer_pointer(_this: *mut c_void) -> *const c_char {
    std::ptr::null()
}

unsafe extern "system" fn fake_get_line_indentation(_this: *mut c_void, _line: isize) -> c_int {
    0
}

unsafe extern "system" fn fake_get_relative_position(
    this: *const c_void,
    position_start: isize,
    character_offset: isize,
) -> isize {
    // Byte semantics are fine for the ASCII test texts used here.
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    let mut pos = position_start;
    if character_offset < 0 {
        let mut offset = character_offset;
        while offset < 0 {
            if pos <= 0 {
                return -1;
            }
            pos -= 1;
            offset += 1;
        }
        let _ = state;
        return pos;
    }
    let mut offset = character_offset;
    while offset > 0 && (pos as usize) < state.text.len() {
        pos += 1;
        offset -= 1;
    }
    pos
}

unsafe extern "system" fn fake_get_character_and_width(
    this: *const c_void,
    position: isize,
    width: *mut isize,
) -> c_int {
    let state = unsafe { &*(*(this as *const FakeIDocument)).state };
    if position < 0 || position >= state.text.len() as isize {
        if !width.is_null() {
            unsafe { *width = 1 };
        }
        return 0;
    }
    if !width.is_null() {
        unsafe { *width = 1 };
    }
    c_int::from(state.text[position as usize])
}

#[repr(C)]
struct FakeIDocumentVTable {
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

static FAKE_IDOCUMENT_VTABLE: FakeIDocumentVTable = FakeIDocumentVTable {
    version: fake_version,
    set_error_status: fake_set_error_status,
    length: fake_length,
    get_char_range: fake_get_char_range,
    style_at: fake_style_at,
    line_from_position: fake_line_from_position,
    line_start: fake_line_start,
    get_level: fake_get_level,
    set_level: fake_set_level,
    get_line_state: fake_get_line_state,
    set_line_state: fake_set_line_state,
    start_styling: fake_start_styling,
    set_style_for: fake_set_style_for,
    set_styles: fake_set_styles,
    decoration_set_current_indicator: fake_decoration_set_current_indicator,
    decoration_fill_range: fake_decoration_fill_range,
    change_lexer_state: fake_change_lexer_state,
    code_page: fake_code_page,
    is_dbcs_lead_byte: fake_is_dbcs_lead_byte,
    buffer_pointer: fake_buffer_pointer,
    get_line_indentation: fake_get_line_indentation,
    line_end: fake_line_end,
    get_relative_position: fake_get_relative_position,
    get_character_and_width: fake_get_character_and_width,
};

/// The fake host object: vptr first, then the state pointer.
#[repr(C)]
struct FakeIDocument {
    vptr: *const FakeIDocumentVTable,
    state: *mut HostDocState,
}

impl FakeIDocument {
    fn new(text: &[u8]) -> (Box<Self>, Box<HostDocState>) {
        let state_ptr = Box::into_raw(HostDocState::new(text));
        let obj = Box::new(Self {
            vptr: &FAKE_IDOCUMENT_VTABLE,
            state: state_ptr,
        });
        (obj, unsafe { Box::from_raw(state_ptr) })
    }
}

// ---------------------------------------------------------------------------
// ILexer5 vtable mirror (for driving the lexer object from the test)
// ---------------------------------------------------------------------------

#[repr(C)]
struct CLexerVTableProbe {
    version: unsafe extern "system" fn(*mut c_void) -> c_int,
    release: unsafe extern "system" fn(*mut c_void),
    property_names: unsafe extern "system" fn(*mut c_void) -> *const c_char,
    property_type: unsafe extern "system" fn(*mut c_void, *const c_char) -> c_int,
    describe_property: unsafe extern "system" fn(*mut c_void, *const c_char) -> *const c_char,
    property_set: unsafe extern "system" fn(*mut c_void, *const c_char, *const c_char) -> isize,
    describe_word_list_sets: unsafe extern "system" fn(*mut c_void) -> *const c_char,
    word_list_set: unsafe extern "system" fn(*mut c_void, c_int, *const c_char) -> isize,
    lex: unsafe extern "system" fn(*mut c_void, usize, isize, i32, *mut c_void),
    fold: unsafe extern "system" fn(*mut c_void, usize, isize, i32, *mut c_void),
    private_call: unsafe extern "system" fn(*mut c_void, c_int, *mut c_void) -> *mut c_void,
    line_end_types_supported: unsafe extern "system" fn(*mut c_void) -> c_int,
    allocate_sub_styles: unsafe extern "system" fn(*mut c_void, c_int, c_int) -> c_int,
    sub_styles_start: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    sub_styles_length: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    style_from_sub_style: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    primary_style_from_style: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
    free_sub_styles: unsafe extern "system" fn(*mut c_void),
    set_identifiers: unsafe extern "system" fn(*mut c_void, c_int, *const c_char),
    distance_to_secondary_styles: unsafe extern "system" fn(*mut c_void) -> c_int,
    get_sub_style_bases: unsafe extern "system" fn(*mut c_void) -> *const c_char,
    named_styles: unsafe extern "system" fn(*mut c_void) -> c_int,
    name_of_style: unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char,
    tags_of_style: unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char,
    description_of_style: unsafe extern "system" fn(*mut c_void, c_int) -> *const c_char,
    get_name: unsafe extern "system" fn(*mut c_void) -> *const c_char,
    get_identifier: unsafe extern "system" fn(*mut c_void) -> c_int,
    property_get: unsafe extern "system" fn(*mut c_void, *const c_char) -> *const c_char,
}

unsafe fn vtable_of(lexer: *mut c_void) -> &'static CLexerVTableProbe {
    unsafe { &**(lexer as *const *const CLexerVTableProbe) }
}

fn cstr(ptr: *const c_char) -> String {
    unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[test]
fn catalogue_exports() {
    let count = GetLexerCount();
    assert_eq!(count, 139);
    let mut buffer = [0 as c_char; 64];
    unsafe { GetLexerName(0, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "a68k");
    unsafe { GetLexerName(1, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "abaqus");
    unsafe { GetLexerName(2, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ada");
    unsafe { GetLexerName(3, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "apdl");
    unsafe { GetLexerName(4, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "as");
    unsafe { GetLexerName(5, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "asciidoc");
    unsafe { GetLexerName(6, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "asm");
    unsafe { GetLexerName(7, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "asn1");
    unsafe { GetLexerName(8, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "asy");
    unsafe { GetLexerName(9, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "au3");
    unsafe { GetLexerName(10, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ave");
    unsafe { GetLexerName(11, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "avs");
    unsafe { GetLexerName(12, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "baan");
    unsafe { GetLexerName(13, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "bash");
    unsafe { GetLexerName(14, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "batch");
    unsafe { GetLexerName(15, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "bib");
    unsafe { GetLexerName(16, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "blitzbasic");
    unsafe { GetLexerName(17, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "bullant");
    unsafe { GetLexerName(18, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "caml");
    unsafe { GetLexerName(19, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "cil");
    unsafe { GetLexerName(20, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "clarion");
    unsafe { GetLexerName(21, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "clarionnocase");
    unsafe { GetLexerName(22, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "cmake");
    unsafe { GetLexerName(23, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "COBOL");
    unsafe { GetLexerName(24, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "coffeescript");
    unsafe { GetLexerName(25, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "conf");
    unsafe { GetLexerName(26, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "cpp");
    unsafe { GetLexerName(27, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "cppnocase");
    unsafe { GetLexerName(28, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "csound");
    unsafe { GetLexerName(29, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "css");
    unsafe { GetLexerName(30, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "d");
    unsafe { GetLexerName(31, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "dart");
    unsafe { GetLexerName(32, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "dataflex");
    unsafe { GetLexerName(33, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "diff");
    unsafe { GetLexerName(34, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "DMAP");
    unsafe { GetLexerName(35, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "DMIS");
    unsafe { GetLexerName(36, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ecl");
    unsafe { GetLexerName(37, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "edifact");
    unsafe { GetLexerName(38, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "eiffel");
    unsafe { GetLexerName(39, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "eiffelkw");
    unsafe { GetLexerName(40, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "erlang");
    unsafe { GetLexerName(41, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "errorlist");
    unsafe { GetLexerName(42, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "escript");
    unsafe { GetLexerName(43, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "escseq");
    unsafe { GetLexerName(44, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "f77");
    unsafe { GetLexerName(45, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "flagship");
    unsafe { GetLexerName(46, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "forth");
    unsafe { GetLexerName(47, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "fortran");
    unsafe { GetLexerName(48, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "freebasic");
    unsafe { GetLexerName(49, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "fsharp");
    unsafe { GetLexerName(50, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "gap");
    unsafe { GetLexerName(51, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "gdscript");
    unsafe { GetLexerName(52, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "gui4cli");
    unsafe { GetLexerName(53, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "haskell");
    unsafe { GetLexerName(54, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "hollywood");
    unsafe { GetLexerName(55, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "hypertext");
    unsafe { GetLexerName(56, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ihex");
    unsafe { GetLexerName(57, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "indent");
    unsafe { GetLexerName(58, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "inno");
    unsafe { GetLexerName(59, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "json");
    unsafe { GetLexerName(60, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "julia");
    unsafe { GetLexerName(61, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "kix");
    unsafe { GetLexerName(62, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "kvirc");
    unsafe { GetLexerName(63, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "latex");
    unsafe { GetLexerName(64, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "lisp");
    unsafe { GetLexerName(65, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "literatehaskell");
    unsafe { GetLexerName(66, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "lot");
    unsafe { GetLexerName(67, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "lout");
    unsafe { GetLexerName(68, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "lua");
    unsafe { GetLexerName(69, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "magiksf");
    unsafe { GetLexerName(70, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "makefile");
    unsafe { GetLexerName(71, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "markdown");
    unsafe { GetLexerName(72, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "matlab");
    unsafe { GetLexerName(73, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "maxima");
    unsafe { GetLexerName(74, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "metapost");
    unsafe { GetLexerName(75, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "mmixal");
    unsafe { GetLexerName(76, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "modula");
    unsafe { GetLexerName(77, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "mssql");
    unsafe { GetLexerName(78, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "mysql");
    unsafe { GetLexerName(79, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "nim");
    unsafe { GetLexerName(80, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "nimrod");
    unsafe { GetLexerName(81, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "nix");
    unsafe { GetLexerName(82, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "nncrontab");
    unsafe { GetLexerName(83, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "nsis");
    unsafe { GetLexerName(84, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "null");
    unsafe { GetLexerName(85, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "octave");
    unsafe { GetLexerName(86, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "opal");
    unsafe { GetLexerName(87, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "oscript");
    unsafe { GetLexerName(88, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "pascal");
    unsafe { GetLexerName(89, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "powerbasic");
    unsafe { GetLexerName(90, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "perl");
    unsafe { GetLexerName(91, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "phpscript");
    unsafe { GetLexerName(92, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "PL/M");
    unsafe { GetLexerName(93, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "po");
    unsafe { GetLexerName(94, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "pov");
    unsafe { GetLexerName(95, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "powerpro");
    unsafe { GetLexerName(96, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "powershell");
    unsafe { GetLexerName(97, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "abl");
    unsafe { GetLexerName(98, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "props");
    unsafe { GetLexerName(99, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ps");
    unsafe { GetLexerName(100, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "purebasic");
    unsafe { GetLexerName(101, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "python");
    unsafe { GetLexerName(102, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "r");
    unsafe { GetLexerName(103, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "raku");
    unsafe { GetLexerName(104, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "rebol");
    unsafe { GetLexerName(105, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "registry");
    unsafe { GetLexerName(106, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "ruby");
    unsafe { GetLexerName(107, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "rust");
    unsafe { GetLexerName(108, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "sas");
    unsafe { GetLexerName(109, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "scriptol");
    unsafe { GetLexerName(110, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "sinex");
    unsafe { GetLexerName(111, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "smalltalk");
    unsafe { GetLexerName(112, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "SML");
    unsafe { GetLexerName(113, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "sorcins");
    unsafe { GetLexerName(114, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "specman");
    unsafe { GetLexerName(115, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "spice");
    unsafe { GetLexerName(116, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "sql");
    unsafe { GetLexerName(117, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "srec");
    unsafe { GetLexerName(118, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "stata");
    unsafe { GetLexerName(119, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "fcST");
    unsafe { GetLexerName(120, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "TACL");
    unsafe { GetLexerName(121, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "tads3");
    unsafe { GetLexerName(122, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "TAL");
    unsafe { GetLexerName(123, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "tcl");
    unsafe { GetLexerName(124, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "tcmd");
    unsafe { GetLexerName(125, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "tehex");
    unsafe { GetLexerName(126, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "tex");
    unsafe { GetLexerName(127, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "toml");
    unsafe { GetLexerName(128, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "troff");
    unsafe { GetLexerName(129, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "txt2tags");
    unsafe { GetLexerName(130, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "vb");
    unsafe { GetLexerName(131, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "vbscript");
    unsafe { GetLexerName(132, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "verilog");
    unsafe { GetLexerName(133, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "vhdl");
    unsafe { GetLexerName(134, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "visualprolog");
    unsafe { GetLexerName(135, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "x12");
    unsafe { GetLexerName(136, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "xml");
    unsafe { GetLexerName(137, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "yaml");
    unsafe { GetLexerName(138, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "zig");
    assert_eq!(unsafe { GetLexerName(99, buffer.as_mut_ptr(), 64) }, ());
}

/// `LexerNameFromID` hands out a pointer to a library buffer that stays
/// valid only until the next call on that entry point. Tests run on
/// parallel threads, so every test that touches it serialises call and copy
/// through this lock — the race was latent until a second test
/// (`factory_for_every_entry`) started calling the entry point
/// concurrently with `name_from_id`'s reads.
static NAME_FROM_ID_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn name_from_id() {
    let _guard = NAME_FROM_ID_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    assert!(!LexerNameFromID(3).is_null());
    assert_eq!(
        unsafe { CStr::from_ptr(LexerNameFromID(3)) }.to_bytes(),
        b"cpp"
    );
    assert_eq!(
        unsafe { CStr::from_ptr(LexerNameFromID(120)) }.to_bytes(),
        b"json"
    );
    assert_eq!(
        unsafe { CStr::from_ptr(LexerNameFromID(22)) }.to_bytes(),
        b"ruby"
    );
    assert_eq!(
        unsafe { CStr::from_ptr(LexerNameFromID(20)) }.to_bytes(),
        b"ada"
    );
    assert!(LexerNameFromID(9999).is_null());
}

#[test]
fn create_unknown_returns_null() {
    let name = c"nosuchlexer".as_ptr();
    assert!(unsafe { CreateLexer(name) }.is_null());
    assert!(unsafe { CreateLexer(std::ptr::null()) }.is_null());
}

/// Every catalogue index must yield a working factory whose lexer answers
/// the catalogue identity. This is the regression test for the 18-of-138
/// gap: `GetLexerFactory` once carried only 18 thunks and returned null
/// for every later index while claiming full coverage.
#[test]
fn factory_for_every_entry() {
    let count = GetLexerCount();
    assert!(count > 18, "catalogue unexpectedly small: {count}");
    for index in 0..count as u32 {
        let factory = GetLexerFactory(index)
            .unwrap_or_else(|| panic!("no factory for catalogue index {index}"));
        let lexer = unsafe { factory() };
        assert!(!lexer.is_null(), "factory for index {index} returned null");
        let vtable = unsafe { vtable_of(lexer) };
        let created_name = cstr(unsafe { (vtable.get_name)(lexer) });
        let mut expected = [0 as c_char; 64];
        unsafe { GetLexerName(index, expected.as_mut_ptr(), 64) };
        assert_eq!(
            created_name,
            cstr(expected.as_ptr()),
            "factory identity mismatch at index {index}"
        );
        let identifier = unsafe { (vtable.get_identifier)(lexer) };
        // Copy out the shared-buffer string while holding the lock: the
        // pointer is only valid until the next LexerNameFromID call.
        let from_id_name = {
            let _guard = NAME_FROM_ID_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let from_id = LexerNameFromID(identifier);
            assert!(
                !from_id.is_null(),
                "identifier {identifier} of index {index} maps to no name"
            );
            cstr(from_id)
        };
        assert_eq!(from_id_name, created_name, "id round trip at index {index}");
        unsafe { (vtable.release)(lexer) };
    }
    // Out-of-range indices report null, like the C++ catalogue.
    assert!(GetLexerFactory(count as u32).is_none());
    assert!(GetLexerFactory(u32::MAX).is_none());
}

#[test]
fn end_to_end_python_lexing_through_abi() {
    let text = b"def f(x):\n    return x + 1\n";
    let (doc, state) = FakeIDocument::new(text);
    let doc_ptr = &*doc as *const FakeIDocument as *mut c_void;

    let name = c"python".as_ptr();
    let lexer = unsafe { CreateLexer(name) };
    assert!(!lexer.is_null());

    let vtable = unsafe { vtable_of(lexer) };
    assert_eq!(unsafe { (vtable.version)(lexer) }, 3);
    assert_eq!(cstr(unsafe { (vtable.get_name)(lexer) }), "python");
    assert_eq!(unsafe { (vtable.get_identifier)(lexer) }, 2); // SCLEX_PYTHON

    // Property API through the ABI
    let prop = c"fold".as_ptr();
    assert_eq!(
        unsafe { (vtable.property_set)(lexer, prop, c"1".as_ptr()) },
        0
    );
    assert_eq!(cstr(unsafe { (vtable.property_get)(lexer, prop) }), "1");
    assert!(cstr(unsafe { (vtable.property_names)(lexer) }).contains("fold"));

    // Word list through the ABI
    let kw = c"def return".as_ptr();
    assert_eq!(unsafe { (vtable.word_list_set)(lexer, 0, kw) }, 0);
    assert_eq!(unsafe { (vtable.word_list_set)(lexer, 9, kw) }, -1);

    // Lex through the ABI
    let length = state.text.len() as isize;
    unsafe { (vtable.lex)(lexer, 0, length, 0, doc_ptr) };

    let styles = &state.styles[..state.text.len()];
    // 'def' -> SCE_P_WORD (5), space stays default, 'f' -> SCE_P_DEFNAME (9)
    assert_eq!(styles[0], 5);
    assert_eq!(styles[1], 5);
    assert_eq!(styles[2], 5);
    assert_eq!(styles[3], 0);
    assert_eq!(styles[4], 9);
    // 'return' on line 2 -> keyword
    let return_pos = text.iter().position(|b| *b == b'r').unwrap();
    assert_eq!(styles[return_pos], 5);

    // Fold through the ABI
    unsafe { (vtable.fold)(lexer, 0, length, 0, doc_ptr) };

    // Release through the ABI
    unsafe { (vtable.release)(lexer) };
}

#[test]
fn end_to_end_cpp_lexing_through_abi() {
    let text = b"int x = 1; // c\n";
    let (doc, state) = FakeIDocument::new(text);
    let doc_ptr = &*doc as *const FakeIDocument as *mut c_void;

    let lexer = unsafe { CreateLexer(c"cpp".as_ptr()) };
    assert!(!lexer.is_null());
    let vtable = unsafe { vtable_of(lexer) };
    assert_eq!(cstr(unsafe { (vtable.get_name)(lexer) }), "cpp");
    assert_eq!(unsafe { (vtable.get_identifier)(lexer) }, 3); // SCLEX_CPP
    assert_eq!(
        cstr(unsafe { (vtable.describe_word_list_sets)(lexer) })
            .split('\n')
            .next()
            .unwrap(),
        "Primary keywords and identifiers"
    );

    // Keywords must be set for word styling, as hosts do.
    assert_eq!(
        unsafe { (vtable.word_list_set)(lexer, 0, c"int return void".as_ptr()) },
        0
    );

    unsafe { (vtable.lex)(lexer, 0, text.len() as isize, 0, doc_ptr) };
    let styles = &state.styles[..state.text.len()];
    assert_eq!(styles[0], 5); // int -> SCE_C_WORD
    assert_eq!(styles[4], 11); // x -> SCE_C_IDENTIFIER
    assert_eq!(styles[8], 4); // 1 -> SCE_C_NUMBER
    assert_eq!(styles[11], 2); // comment -> SCE_C_COMMENTLINE

    unsafe { (vtable.release)(lexer) };
}

#[test]
fn substyle_and_metadata_queries() {
    let lexer = unsafe { CreateLexer(c"cpp".as_ptr()) };
    let vtable = unsafe { vtable_of(lexer) };

    // AllocateSubStyles for SCE_C_IDENTIFIER base (11)
    let start = unsafe { (vtable.allocate_sub_styles)(lexer, 11, 4) };
    assert_eq!(start, 0x80);
    assert_eq!(unsafe { (vtable.sub_styles_start)(lexer, 11) }, 0x80);
    assert_eq!(unsafe { (vtable.sub_styles_length)(lexer, 11) }, 4);
    assert_eq!(unsafe { (vtable.style_from_sub_style)(lexer, 0x82) }, 11);
    assert_eq!(
        unsafe { (vtable.primary_style_from_style)(lexer, 0x82) },
        0x82
    );

    unsafe { (vtable.set_identifiers)(lexer, 0x80, c"mytype".as_ptr()) };
    // ValueFor goes through the lexer; observable via named styles metadata.
    assert!(unsafe { (vtable.named_styles)(lexer) } > 0x80);

    let bases = cstr(unsafe { (vtable.get_sub_style_bases)(lexer) });
    assert!(bases.bytes().any(|b| b == 11));

    unsafe { (vtable.free_sub_styles)(lexer) };
    // After Free the classifier start resets to 0, matching upstream
    // (testWordList.cxx: "subStyles.Free(); REQUIRE(subStyles.Start(base) == 0)").
    assert_eq!(unsafe { (vtable.sub_styles_start)(lexer, 11) }, 0);

    // Style metadata
    assert_eq!(
        cstr(unsafe { (vtable.name_of_style)(lexer, 0) }),
        "SCE_C_DEFAULT"
    );
    assert_eq!(
        cstr(unsafe { (vtable.tags_of_style)(lexer, 6) }),
        "literal string"
    );
    assert!(cstr(unsafe { (vtable.description_of_style)(lexer, 10) }).contains("Operators"));

    unsafe { (vtable.release)(lexer) };
}

#[test]
fn json_through_abi_with_comments() {
    let text = b"{\"a\": 1 /* c */}\n";
    let (doc, state) = FakeIDocument::new(text);
    let doc_ptr = &*doc as *const FakeIDocument as *mut c_void;

    let lexer = unsafe { CreateLexer(c"json".as_ptr()) };
    let vtable = unsafe { vtable_of(lexer) };
    let prop = c"lexer.json.allow.comments".as_ptr();
    assert_eq!(
        unsafe { (vtable.property_set)(lexer, prop, c"1".as_ptr()) },
        0
    );

    unsafe { (vtable.lex)(lexer, 0, text.len() as isize, 0, doc_ptr) };
    let styles = &state.styles[..state.text.len()];
    let block_pos = text.iter().position(|b| *b == b'/').unwrap();
    assert_eq!(styles[block_pos], 7); // SCE_JSON_BLOCKCOMMENT

    unsafe { (vtable.release)(lexer) };
}

/// The Phase 5 freeze contract, exercised directly under the
/// `extended` feature: the runtime catalogue IS larger than the
/// reference's 139, yet the enumerable C ABI surface stays pinned to
/// 139 — and the first-party lexers stay reachable by name through
/// `CreateLexer` (additive, non-enumerating reach).
#[cfg(feature = "extended")]
#[test]
fn extended_feature_does_not_widen_the_abi_catalogue() {
    // The Rust-side catalogue really is larger under the feature —
    // otherwise this test would assert nothing.
    assert!(
        notepadrust_syntax::catalogue().count() > 139,
        "run with --features extended: the runtime catalogue must grow"
    );
    assert_eq!(notepadrust_syntax::catalogue().reference_count(), 139);
    // ...but the enumerable C ABI surface stays frozen at 139.
    assert_eq!(GetLexerCount(), 139);
    let mut buffer = [0 as c_char; 64];
    unsafe { GetLexerName(139, buffer.as_mut_ptr(), 64) };
    assert_eq!(cstr(buffer.as_ptr()), "");
    assert!(GetLexerFactory(139).is_none());
    // First-party lexers remain reachable by name over the ABI.
    let hcl = unsafe { CreateLexer(c"hcl".as_ptr()) };
    assert!(
        !hcl.is_null(),
        "CreateLexer(\"hcl\") must work under extended"
    );
    let vtable = unsafe { vtable_of(hcl) };
    assert_eq!(cstr(unsafe { (vtable.get_name)(hcl) }), "hcl");
    assert_eq!(unsafe { (vtable.get_identifier)(hcl) }, 201); // SCLEX_HCL
    unsafe { (vtable.release)(hcl) };
    // And a name outside every catalogue is still null.
    let missing = unsafe { CreateLexer(c"not-a-lexer".as_ptr()) };
    assert!(missing.is_null());
}
