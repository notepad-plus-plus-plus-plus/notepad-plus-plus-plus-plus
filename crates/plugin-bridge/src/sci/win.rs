//! The Windows side of the Scintilla gateway (design §5.4's dispatch
//! mechanics): the SciCompat window procedure routes engine-range
//! messages through [`Bridge::prepare`]/[`Bridge::dispatch`]/
//! [`PreparedCall::flush`]/[`Bridge::after_dispatch`], and the
//! plugin memory adapter reads and writes the caller's buffers
//! through `VirtualQuery`-probed accesses.
//!
//! The prepare/dispatch/flush split is the safety property: plugin
//! pointers are read before the engine or host state is touched and
//! written back after those borrows end — no plugin pointer is
//! dereferenced while engine or application state is mutably
//! borrowed.
//!
//! Message routing: numbers in the engine's message space (the
//! `SCI_*` 2000-range and the lexer-property 4000-range) go through
//! the gateway; everything else — window-manager messages like
//! `WM_GETTEXT`, notifications, paint traffic — takes the default
//! path, exactly the M1 behavior (upstream Scintilla's window
//! answers nothing to `WM_GETTEXT` either).

use core::ffi::c_void;

use crate::host::PluginSet;
use crate::interop::BridgeHost;
use crate::sci::Bridge;
use crate::sci::CallMemory;
use crate::sink::Target;
use crate::sink::ViewId;

/// The engine-message number space routed through the gateway: the
/// classic `SCI_*` messages (2000–2999) and the lexer-property
/// messages (4000–4999).
fn is_engine_message(message: u32) -> bool {
    (2000..3000).contains(&message) || (4000..5000).contains(&message)
}

// VirtualQuery lives in kernel32, which the msvc target links by
// default.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(
        address: *const c_void,
        info: *mut MemoryBasicInformation,
        length: usize,
    ) -> usize;
}

/// The `MEMORY_BASIC_INFORMATION` mirror (Win64 layout, 48 bytes).
#[repr(C)]
struct MemoryBasicInformation {
    base_address: *mut c_void,
    allocation_base: *mut c_void,
    allocation_protect: u32,
    #[allow(dead_code)]
    partition_id: u16,
    region_size: usize,
    state: u32,
    protect: u32,
    #[allow(dead_code)]
    type_: u32,
}

// Page protection flags (WinNT.h).
const PAGE_NOACCESS: u32 = 0x01;
const PAGE_READONLY: u32 = 0x02;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_WRITECOPY: u32 = 0x08;
const PAGE_EXECUTE_READ: u32 = 0x20;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;
const PAGE_GUARD: u32 = 0x100;
const MEM_COMMIT: u32 = 0x1000;

/// True when the protection flags allow reading.
fn readable(protect: u32) -> bool {
    let mask = PAGE_GUARD | PAGE_NOACCESS;
    if protect & mask != 0 {
        return false;
    }
    matches!(
        protect & 0xFF,
        PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY
    )
}

/// True when the protection flags allow writing.
fn writable(protect: u32) -> bool {
    let mask = PAGE_GUARD | PAGE_NOACCESS | PAGE_READONLY;
    if protect & mask != 0 {
        return false;
    }
    matches!(
        protect & 0xFF,
        PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
    )
}

/// The committed, contiguous length starting at `ptr` whose pages
/// satisfy `allow`, capped at `max_len`; zero when the first page
/// fails.
#[allow(unsafe_code)]
unsafe fn probe_length(ptr: isize, max_len: usize, allow: fn(u32) -> bool) -> usize {
    let mut probed = 0usize;
    while probed < max_len {
        let address = (ptr + probed as isize) as *const c_void;
        let mut info = MemoryBasicInformation {
            base_address: core::ptr::null_mut(),
            allocation_base: core::ptr::null_mut(),
            allocation_protect: 0,
            partition_id: 0,
            region_size: 0,
            state: 0,
            protect: 0,
            type_: 0,
        };
        // SAFETY: `info` mirrors the Win64 structure; VirtualQuery
        // writes at most `size_of::<MemoryBasicInformation>()` bytes.
        let returned = unsafe {
            VirtualQuery(
                address,
                &mut info,
                core::mem::size_of::<MemoryBasicInformation>(),
            )
        };
        if returned == 0 || info.state != MEM_COMMIT || !allow(info.protect) {
            return if probed == 0 { 0 } else { probed };
        }
        let region = info.base_address as usize + info.region_size;
        let next = (region - (ptr as usize + probed)).min(max_len - probed);
        probed += next;
    }
    probed
}

/// The in-process plugin memory adapter: reads and writes the
/// caller's buffers after probing them with `VirtualQuery`, so a
/// wild pointer is reported as an unreadable buffer instead of
/// crashing the host (the reference dereferences blindly; the
/// bridge's crash policy (M8) hardens further).
pub struct WinCallMemory;

impl CallMemory for WinCallMemory {
    #[allow(unsafe_code)]
    fn read_bytes(&self, ptr: isize, len: usize) -> Option<Vec<u8>> {
        if ptr == 0 || len == 0 {
            return Some(Vec::new());
        }
        // SAFETY: the range was probed readable; the plugin is
        // in-process, so the bytes are this process's own.
        let probed = unsafe { probe_length(ptr, len, readable) };
        if probed < len {
            return None;
        }
        let slice = unsafe { core::slice::from_raw_parts(ptr as *const u8, len) };
        Some(slice.to_vec())
    }

    #[allow(unsafe_code)]
    fn read_z_bytes(&self, ptr: isize, max: usize) -> Option<Vec<u8>> {
        if ptr == 0 {
            return Some(Vec::new());
        }
        // Probe the whole window, then stop at the first NUL.
        // SAFETY: as `read_bytes`.
        let probed = unsafe { probe_length(ptr, max, readable) };
        if probed == 0 {
            return None;
        }
        let slice = unsafe { core::slice::from_raw_parts(ptr as *const u8, probed) };
        let end = slice.iter().position(|&b| b == 0).unwrap_or(probed);
        Some(slice[..end].to_vec())
    }

    #[allow(unsafe_code)]
    fn write_bytes(&mut self, ptr: isize, bytes: &[u8]) -> bool {
        if ptr == 0 || bytes.is_empty() {
            return ptr != 0;
        }
        // SAFETY: the range was probed writable; the copy length is
        // exactly the probed range.
        let probed = unsafe { probe_length(ptr, bytes.len(), writable) };
        if probed < bytes.len() {
            return false;
        }
        let target = unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, bytes.len()) };
        target.copy_from_slice(bytes);
        true
    }
}

/// One SciCompat message's full path: the gateway's four steps over
/// the real plugin memory. Returns the message's result.
///
/// SAFETY contract: `core`, `host`, and `plugins` point at live
/// objects on this thread, and no other exclusive borrow of them is
/// held by the caller (the sink state's C-style re-derivation rule:
/// every dispatch re-derives its state).
#[allow(unsafe_code)]
pub(crate) unsafe fn route(
    core: *mut Bridge,
    host: *mut dyn BridgeHost,
    plugins: *mut PluginSet,
    view: ViewId,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    if core.is_null() || host.is_null() || plugins.is_null() {
        // The gateway is not wired (M1 wiring): nothing to route.
        return 0;
    }
    let mut memory = WinCallMemory;
    // SAFETY: the pointers are the sink state's, live and unaliased
    // for the duration of this dispatch (the re-derivation rule).
    let (core, host, plugins) = unsafe { (&mut *core, &mut *host, &mut *plugins) };
    let mut call = core.prepare(host, view, message, w_param, l_param, &memory);
    let result = core.dispatch(host, plugins, view, message, w_param, l_param, &mut call);
    let flushed = call.flush(result, &mut memory);
    if !flushed {
        // A failed write-back (an unwritable output buffer) is
        // reported, not fatal: the message still returns its result,
        // like the reference's unchecked copy would.
        eprintln!(
            "plugin bridge: could not write the output of message {message} \
             back to the plugin's buffer"
        );
    }
    core.after_dispatch(plugins, view);
    result
}

/// True when the message belongs to the engine's number space and
/// should be routed through the gateway (the sink calls this).
pub(crate) fn routeable(message: u32) -> bool {
    is_engine_message(message)
}

/// The target-cast helper the sink uses: flattens the registry's
/// lookup into the view id the gateway routes by.
pub(crate) fn view_of(target: Option<Target>) -> Option<ViewId> {
    match target {
        Some(Target::View(view)) => Some(view),
        _ => None,
    }
}
