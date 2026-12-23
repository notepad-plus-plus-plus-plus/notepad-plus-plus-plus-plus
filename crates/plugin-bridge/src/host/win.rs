//! The Windows half of the plugin manager: loading real plugin DLLs.
//!
//! This module implements [`PluginLoader`] and [`PluginModule`] over
//! the Win32 loader: the PE architecture gate from the file bytes,
//! `LoadLibraryExW` with the reference's search flags, export
//! resolution in protocol order, and the export calls themselves.
//!
//! Every raw-pointer concern of the bridge lives here (and later in
//! `sink`, `guest`, and `direct`); the module carries the crate's
//! only `#[allow(unsafe_code)]`. Each block states its safety
//! argument. The trust boundary is the plugin itself: a plugin that
//! returns garbage pointers crashes in the reference host too; the
//! bridge bounds what it can (the name read, the array count) and
//! crashes on the rest, exactly like the reference.

use core::ffi::c_void;
use core::mem::offset_of;
use core::mem::size_of;
use core::ptr;

use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use crate::abi::FuncItem;
use crate::abi::NppData;
use crate::abi::SCNotification;
use crate::discovery::PluginCandidate;
use crate::host::FuncItemData;
use crate::host::LoadError;
use crate::host::PluginLoader;
use crate::host::PluginModule;
use crate::marshal::utf16_to_str;
use crate::pe::PeHeader;
use crate::pe::machine;

// The host process's PE machine type. The bridge ships x64-only, like
// the reference's x64 build rejecting 32-bit plugins.
const HOST_MACHINE: u16 = machine::AMD64;

// The command-id space (22000–22999) is also the upper bound on a
// plugin's declared command count: more commands could never receive
// ids, so the array is rejected up front instead of read.
const MAX_FUNC_ITEMS: usize = 1000;

// `getName` results are NUL-terminated `wchar_t` strings of
// plugin-chosen length; the read is bounded so a stray pointer cannot
// walk unbounded memory. Real plugin names are far below this.
const NAME_MAX_UNITS: usize = 4096;

// How many file bytes to read for the PE architecture gate. The DOS
// header plus stub and the PE signature live well inside 8 KiB for
// every real DLL.
const PE_READ_BYTES: usize = 8192;

// Win32 imports. Only the loader needs these declarations; the types
// are pointer-width and the functions are `WINAPI` ("system").
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

// LOAD_LIBRARY_SEARCH_* ordinals: the DLL's own directory and the
// default search directories are on the path, the working directory
// is not (the reference's load flags).
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;

// Export signatures, in protocol order. All exports are `__cdecl`; on
// x64 there is a single calling convention. `setInfo` takes its
// `NppData` by value: the 24-byte aggregate passes by reference to a
// caller-made copy under the Win64 ABI, which rustc and MSVC agree
// on — the M1 conformance plugin exercises this call on CI.
type IsUnicodeFn = unsafe extern "C" fn() -> i32;
type SetInfoFn = unsafe extern "C" fn(NppData);
type GetNameFn = unsafe extern "C" fn() -> *const u16;
type GetFuncsArrayFn = unsafe extern "C" fn(*mut i32) -> *mut FuncItem;
type BeNotifiedFn = unsafe extern "C" fn(*mut SCNotification);
type MessageProcFn = unsafe extern "C" fn(u32, usize, isize) -> isize;

/// The platform loader: turns candidates into loaded modules.
pub struct WinLoader;

impl WinLoader {
    /// Creates the loader. One loader can load any number of
    /// candidates; it holds no per-plugin state.
    pub fn new() -> Self {
        WinLoader
    }
}

impl Default for WinLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginLoader for WinLoader {
    fn load(&mut self, candidate: &PluginCandidate) -> Result<Box<dyn PluginModule>, LoadError> {
        // 1. Architecture gate, from the file bytes, before any code
        //    from the DLL can run.
        let head = read_prefix(&candidate.dll_path, PE_READ_BYTES)
            .map_err(|_| LoadError::LibraryFailed)?;
        match crate::pe::read_machine(&head) {
            PeHeader::Machine(machine) => {
                if machine != HOST_MACHINE {
                    return Err(LoadError::WrongArchitecture { machine });
                }
            }
            PeHeader::Malformed => return Err(LoadError::MalformedImage),
        }

        // 2. Load the library. The DLL's own directory is searched
        //    (its dependencies sit next to it); the CWD is not.
        let wide: Vec<u16> = candidate
            .dll_path
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        // SAFETY: `wide` is a NUL-terminated, validly encoded path;
        // the reserved parameter is documented as null.
        let lib = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
            )
        };
        if lib.is_null() {
            return Err(LoadError::LibraryFailed);
        }

        // 3. Resolve the exports in protocol order. Every failure path
        //    frees the library: the module owns `lib` only on success.
        // SAFETY: `lib` is a live LoadLibraryExW result; the `c"…"`
        // literals are static NUL-terminated names.
        let is_unicode_proc = unsafe { GetProcAddress(lib, c"isUnicode".as_ptr().cast()) };
        if is_unicode_proc.is_null() {
            // The reference treats a missing isUnicode as an ANSI
            // plugin and refuses it.
            // SAFETY: `lib` is live and has not been freed elsewhere.
            unsafe { FreeLibrary(lib) };
            return Err(LoadError::AnsiPlugin);
        }
        // SAFETY: the non-null proc is the resolved export of a known
        // name; the plugin interface fixes the signature, and the
        // annotated transmute is pointer-to-pointer width.
        let is_unicode_fn: IsUnicodeFn =
            unsafe { core::mem::transmute::<*mut c_void, IsUnicodeFn>(is_unicode_proc) };

        // SAFETY: as above, for the optional exports.
        let set_info_proc = unsafe { GetProcAddress(lib, c"setInfo".as_ptr().cast()) };
        let set_info_fn: Option<SetInfoFn> = if set_info_proc.is_null() {
            None
        } else {
            Some(unsafe { core::mem::transmute::<*mut c_void, SetInfoFn>(set_info_proc) })
        };
        let get_name_proc = unsafe { GetProcAddress(lib, c"getName".as_ptr().cast()) };
        let get_name_fn: Option<GetNameFn> = if get_name_proc.is_null() {
            None
        } else {
            Some(unsafe { core::mem::transmute::<*mut c_void, GetNameFn>(get_name_proc) })
        };

        // SAFETY: as above, for the required exports.
        let get_funcs_proc = unsafe { GetProcAddress(lib, c"getFuncsArray".as_ptr().cast()) };
        let be_notified_proc = unsafe { GetProcAddress(lib, c"beNotified".as_ptr().cast()) };
        let message_proc = unsafe { GetProcAddress(lib, c"messageProc".as_ptr().cast()) };
        for (proc_name, proc) in [
            ("getFuncsArray", get_funcs_proc),
            ("beNotified", be_notified_proc),
            ("messageProc", message_proc),
        ] {
            if proc.is_null() {
                // SAFETY: `lib` is live and none of the failure paths
                // above freed it.
                unsafe { FreeLibrary(lib) };
                return Err(LoadError::MissingExport(proc_name));
            }
        }
        // SAFETY: the three procs were just checked non-null; the
        // plugin interface fixes the signatures.
        let get_funcs_fn: GetFuncsArrayFn =
            unsafe { core::mem::transmute::<*mut c_void, GetFuncsArrayFn>(get_funcs_proc) };
        let be_notified_fn: BeNotifiedFn =
            unsafe { core::mem::transmute::<*mut c_void, BeNotifiedFn>(be_notified_proc) };
        let message_proc_fn: MessageProcFn =
            unsafe { core::mem::transmute::<*mut c_void, MessageProcFn>(message_proc) };

        Ok(Box::new(WinModule {
            lib,
            is_unicode_fn,
            set_info_fn,
            get_name_fn,
            get_funcs_fn,
            be_notified_fn,
            message_proc_fn,
            funcs: None,
        }))
    }
}

/// The plugin's command array, as returned by `getFuncsArray`.
/// Retained for the id write-back and command invocation.
struct FuncsArray {
    base: *mut FuncItem,
    len: usize,
}

/// One loaded plugin DLL: the library plus its six resolved exports.
pub struct WinModule {
    lib: *mut c_void,
    is_unicode_fn: IsUnicodeFn,
    set_info_fn: Option<SetInfoFn>,
    get_name_fn: Option<GetNameFn>,
    get_funcs_fn: GetFuncsArrayFn,
    be_notified_fn: BeNotifiedFn,
    message_proc_fn: MessageProcFn,
    funcs: Option<FuncsArray>,
}

impl WinModule {
    /// Reads the pointer-sized field at `offset` inside array entry
    /// `index`, as a raw `usize`.
    ///
    /// SAFETY: `base` must be the live `getFuncsArray` result,
    /// `index < len`, and `offset + 8` within `size_of::<FuncItem>()`.
    unsafe fn read_ptr_field(base: *mut FuncItem, index: usize, offset: usize) -> usize {
        // SAFETY (inner): caller guarantees the bounds; the read is
        // unaligned-tolerant by construction.
        unsafe {
            let entry =
                (base as *const u8).add(index * size_of::<FuncItem>() + offset) as *const usize;
            ptr::read_unaligned(entry)
        }
    }

    /// Reads the entry's 64-unit name buffer.
    ///
    /// SAFETY: same bounds contract as [`read_ptr_field`].
    unsafe fn read_entry_name(base: *mut FuncItem, index: usize) -> [u16; 64] {
        let mut buffer = [0u16; 64];
        // SAFETY (inner): caller guarantees the bounds; the copy reads
        // exactly the 64-unit fixed field.
        unsafe {
            let src = (base as *const u8)
                .add(index * size_of::<FuncItem>() + offset_of!(FuncItem, item_name))
                as *const u16;
            ptr::copy_nonoverlapping(src, buffer.as_mut_ptr(), 64);
        }
        buffer
    }

    /// Reads the entry's check flag byte.
    ///
    /// SAFETY: same bounds contract as [`read_ptr_field`].
    unsafe fn read_entry_checked(base: *mut FuncItem, index: usize) -> bool {
        // SAFETY (inner): caller guarantees the bounds; one flag byte.
        unsafe {
            let slot = (base as *const u8)
                .add(index * size_of::<FuncItem>() + offset_of!(FuncItem, init2_check));
            ptr::read_unaligned(slot) != 0
        }
    }
}

impl PluginModule for WinModule {
    fn is_unicode(&mut self) -> bool {
        // SAFETY: resolved and typed at load; BOOL is i32.
        unsafe { (self.is_unicode_fn)() != 0 }
    }

    fn set_info(&mut self, data: &NppData) {
        if let Some(set_info) = self.set_info_fn {
            // SAFETY: resolved and typed at load; the by-value struct
            // follows the shared Win64 aggregate rule.
            unsafe { set_info(*data) };
        }
    }

    fn name(&mut self) -> Option<String> {
        let get_name = self.get_name_fn?;
        // SAFETY: resolved and typed at load.
        let wide = unsafe { get_name() };
        if wide.is_null() {
            return None;
        }
        // Bounded NUL scan: a plugin-chosen length, but a stray
        // pointer cannot walk past the cap. No terminator within the
        // cap means the string is unusable.
        let mut units = Vec::new();
        for i in 0..NAME_MAX_UNITS {
            // SAFETY: `wide` is non-null; reads stay within the cap.
            let unit = unsafe { ptr::read_unaligned(wide.add(i)) };
            if unit == 0 {
                return utf16_to_str(&units).ok();
            }
            units.push(unit);
        }
        None
    }

    fn funcs(&mut self) -> Option<Vec<FuncItemData>> {
        let mut count: i32 = 0;
        // SAFETY: required export resolved at load; the out-pointer is
        // a valid i32 stack slot.
        let base = unsafe { (self.get_funcs_fn)(&mut count as *mut i32) };
        if base.is_null() {
            return None;
        }
        // A non-positive count, or one the id space can never address,
        // is an unusable array.
        if count <= 0 || count as usize > MAX_FUNC_ITEMS {
            return None;
        }
        let len = count as usize;
        self.funcs = Some(FuncsArray { base, len });

        let mut entries = Vec::with_capacity(len);
        for index in 0..len {
            // SAFETY: index < len against the live array the plugin
            // just returned; every read below stays inside the entry.
            let name_units = unsafe { Self::read_entry_name(base, index) };
            let callable =
                unsafe { Self::read_ptr_field(base, index, offset_of!(FuncItem, p_func)) != 0 };
            let init_checked = unsafe { Self::read_entry_checked(base, index) };
            let shortcut_ptr =
                unsafe { Self::read_ptr_field(base, index, offset_of!(FuncItem, p_sh_key)) };
            // SAFETY: the shortcut pointer is plugin-owned, read at
            // most 4 bytes; a bogus pointer faults like it does in the
            // reference (SEH hardening lands with M8).
            let shortcut = if shortcut_ptr != 0 {
                Some(unsafe { ptr::read_unaligned(shortcut_ptr as *const crate::abi::ShortcutKey) })
            } else {
                None
            };
            // The entry name is a fixed 64-unit buffer; decode to the
            // NUL, rejecting invalid UTF-16 by failing the whole read.
            let name_len = name_units.iter().position(|&u| u == 0).unwrap_or(64);
            let name = utf16_to_str(&name_units[..name_len]).ok()?;
            entries.push(FuncItemData {
                name,
                callable,
                init_checked,
                shortcut,
            });
        }
        Some(entries)
    }

    fn set_cmd_id(&mut self, index: usize, cmd_id: i32) -> bool {
        let Some(funcs) = &self.funcs else {
            return false;
        };
        if index >= funcs.len {
            return false;
        }
        // SAFETY: index is bounds-checked against the retained array;
        // the slot is the entry's plain i32 field.
        unsafe {
            let slot = (funcs.base as *mut u8)
                .add(index * size_of::<FuncItem>() + offset_of!(FuncItem, cmd_id))
                as *mut i32;
            ptr::write_unaligned(slot, cmd_id);
        }
        true
    }

    fn notify(&mut self, notification: &mut SCNotification) {
        // SAFETY: required export resolved at load; the pointer is a
        // live stack struct for the duration of the call.
        unsafe { (self.be_notified_fn)(notification as *mut SCNotification) };
    }

    fn message_proc(&mut self, message: u32, w_param: usize, l_param: isize) -> isize {
        // SAFETY: required export resolved at load.
        unsafe { (self.message_proc_fn)(message, w_param, l_param) }
    }

    fn invoke(&mut self, index: usize) -> bool {
        let Some(funcs) = &self.funcs else {
            return false;
        };
        if index >= funcs.len {
            return false;
        }
        // SAFETY: bounds-checked read of the entry's function pointer
        // field from the retained array.
        let raw = unsafe { Self::read_ptr_field(funcs.base, index, offset_of!(FuncItem, p_func)) };
        if raw == 0 {
            return false;
        }
        // SAFETY: the value came from the plugin's own command array;
        // calling plugin code through it is the interface contract (a
        // crash inside it is plugin territory, as in the reference).
        let command: extern "C" fn() =
            unsafe { core::mem::transmute::<usize, extern "C" fn()>(raw) };
        command();
        true
    }
}

impl Drop for WinModule {
    fn drop(&mut self) {
        // SAFETY: the module owns the library from LoadLibraryExW until
        // here; drop runs on the UI thread with no plugin callback on
        // the stack (NPPN_SHUTDOWN already delivered).
        unsafe { FreeLibrary(self.lib) };
    }
}

/// Reads up to `limit` bytes of a file into a buffer.
fn read_prefix(path: &Path, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0u8; limit];
    let mut filled = 0;
    while filled < limit {
        let n = file.read(&mut buffer[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    buffer.truncate(filled);
    Ok(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn func_item_offsets_feed_the_byte_accessors() {
        // The byte-level field access relies on the layout locked by
        // the abi tests; restate the invariants here so a layout
        // change fails next to the accessors that depend on it.
        assert_eq!(size_of::<FuncItem>(), 152);
        assert_eq!(offset_of!(FuncItem, item_name), 0);
        assert_eq!(offset_of!(FuncItem, p_func), 128);
        assert_eq!(offset_of!(FuncItem, cmd_id), 136);
        assert_eq!(offset_of!(FuncItem, init2_check), 140);
        assert_eq!(offset_of!(FuncItem, p_sh_key), 144);
    }

    #[test]
    fn read_prefix_truncates_at_file_size() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("stub.dll");
        std::fs::write(&path, b"MZ short").expect("write");
        let head = read_prefix(&path, PE_READ_BYTES).expect("read");
        assert_eq!(head, b"MZ short");
    }

    #[test]
    fn read_prefix_missing_file_is_an_error() {
        assert!(read_prefix(Path::new("/nonexistent/plugin.dll"), 64).is_err());
    }
}
