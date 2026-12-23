//! The Windows window sinks: the main-window subclass and the hidden
//! SciCompat editor children (design §5.3).
//!
//! After the application creates its main window, [`attach`]
//! subclasses the window with `npp_main_proc`, creates the two hidden
//! `WS_CHILD` editor windows the plugins will be told about, and
//! registers them in the sink registry. Every plugin-visible handle
//! is a real window: a plugin's `SendMessage` lands in a genuine
//! window procedure on the UI thread, with Windows itself providing
//! the cross-thread marshaling and blocking semantics.
//!
//! The subclass routes:
//!
//! - `WM_COMMAND` with the id in the plugin menu range (22000–22999):
//!   run the mapped command, return `TRUE`, no relay — the reference
//!   returns early for this range. An unknown id in the range falls
//!   through to the default path, like the reference's failed lookup.
//! - `WM_COMMAND` with the id in the dynamic range (23000–24999):
//!   relay to every plugin's `messageProc` and return `TRUE` — the
//!   allocating plugin handles its own ids.
//! - NPPM-range messages: relayed after the default path (the NPPM
//!   gateway itself is M4; until then those messages reach the
//!   default handler, which ignores them, and the relay still runs).
//! - Everything else: call the original procedure, relay, and return
//!   its result.
//!
//! Re-entrancy: each message re-derives its state from the thread's
//! sink slot (raw pointers), the design's "every dispatch re-derives
//! its state" rule. The full no-borrow-spans-a-plugin-call hardening
//! belongs to the M2 notification core; the discipline here is the
//! C-style raw-pointer re-derivation the reference itself uses.
//!
//! Scope: one main window (the application is single-window); attach
//! is called once per window on its UI thread.

use core::ffi::c_void;

use std::cell::RefCell;

use crate::abi::consts::{ID_PLUGINS_CMD, ID_PLUGINS_CMD_DYNAMIC};
use crate::host::PluginSet;
use crate::interop::BridgeHost;
use crate::sci::Bridge;
use crate::sink::SinkRegistry;
use crate::sink::Target;
use crate::sink::ViewId;

// Window styles and messages used here.
const WM_COMMAND: u32 = 0x0111;
const WS_CHILD: u32 = 0x4000_0000;
const GWLP_WNDPROC: i32 = -4;
const TRUE: isize = 1;

// The dynamic command-id range the router relays for (the allocator's
// inclusive limit 24999 plus one).
const DYNAMIC_RANGE_END: u32 = 25_000;

// The window class of the editor children. Class registration is
// per-process; the name is our own. NUL-terminated, widened at
// compile time (the name is ASCII).
const SCICOMPAT_CLASS: [u16; 17] = {
    const NAME: &[u8] = b"NotepadSciCompat";
    let mut units = [0u16; 17];
    let mut i = 0;
    while i < NAME.len() {
        units[i] = NAME[i] as u16;
        i += 1;
    }
    units
};

// Win32 imports. The window functions live in user32, which is not in
// the msvc target's default link set (kernel32 is); the link
// attribute adds it for every consumer of this crate, including the
// crate's own test binaries.
#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowLongPtrW(window: isize, index: i32, value: isize) -> isize;
    fn CallWindowProcW(
        proc: isize,
        window: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize;
    fn DefWindowProcW(window: isize, message: u32, w_param: usize, l_param: isize) -> isize;
    fn RegisterClassExW(class: *const Wndclassexw) -> u16;
    fn UnregisterClassW(class_name: *const u16, instance: *mut c_void) -> i32;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> isize;
    fn DestroyWindow(window: isize) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

/// The `WNDCLASSEXW` mirror (Win64 layout, 80 bytes).
#[repr(C)]
struct Wndclassexw {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut c_void,
}

/// Why an attach failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkError {
    /// The window class could not be registered.
    ClassRegistrationFailed,
    /// An editor child window could not be created.
    ChildCreationFailed,
    /// The main window could not be subclassed.
    SubclassFailed,
}

impl core::fmt::Display for SinkError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SinkError::ClassRegistrationFailed => {
                write!(f, "the bridge window class could not be registered")
            }
            SinkError::ChildCreationFailed => {
                write!(f, "a bridge editor window could not be created")
            }
            SinkError::SubclassFailed => {
                write!(f, "the main window could not be subclassed")
            }
        }
    }
}

impl std::error::Error for SinkError {}

/// The per-thread sink state the window procedures re-derive from.
struct SinkState {
    /// The application-owned plugin set (raw: procedures re-derive
    /// access per message; the app keeps the set alive until detach).
    plugins: *mut PluginSet,
    /// The bridge core (the sci gateway and pump; null under the M1
    /// wiring, which routes no editor messages).
    core: *mut Bridge,
    /// The application's host services (raw: as `plugins`; `None`
    /// under the M1 wiring — a null trait-object pointer cannot be
    /// constructed directly, so the gateway wiring is `Some` and
    /// the M1 wiring is `None`).
    host: Option<*mut dyn BridgeHost>,
    /// The HWND-to-target registry.
    registry: SinkRegistry,
    /// The main window's original procedure.
    original_proc: isize,
}

thread_local! {
    static SINK: RefCell<Option<SinkState>> = const { RefCell::new(None) };
}

/// The attached sinks of one main window: the borrow token for the
/// subclass and the two editor children. Dropping it restores the
/// original window procedure, destroys the children, and clears the
/// thread state — after the application has delivered `NPPN_SHUTDOWN`
/// and dropped nothing yet.
pub struct Attached {
    main_window: isize,
    sci_main: isize,
    sci_second: isize,
    original_proc: isize,
}

impl Attached {
    /// The main window handle (the one the subclass was installed on).
    pub fn main_window(&self) -> isize {
        self.main_window
    }

    /// The view-0 editor handle plugins were told about.
    pub fn scintilla_main(&self) -> isize {
        self.sci_main
    }

    /// The view-1 editor handle plugins were told about.
    pub fn scintilla_second(&self) -> isize {
        self.sci_second
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        // Restore the original procedure first: no further message
        // routes through the bridge, so the state can go next.
        // SAFETY: the value came from the matching SetWindowLongPtrW
        // at attach time on this same window.
        unsafe {
            SetWindowLongPtrW(self.main_window, GWLP_WNDPROC, self.original_proc);
            DestroyWindow(self.sci_second);
            DestroyWindow(self.sci_main);
            UnregisterClassW(SCICOMPAT_CLASS.as_ptr(), instance());
        }
        SINK.with(|sink| {
            *sink.borrow_mut() = None;
        });
    }
}
/// Attaches the sinks to the application's main window (the M1
/// wiring: no editor-message routing).
///
/// `plugins` is the application-owned plugin set; it must outlive the
/// returned `Attached` and must not be moved. The editor handles are
/// available on the token and through [`PluginSet::set_npp_data`]
/// before any plugin loads.
pub fn attach(main_window: isize, plugins: &mut PluginSet) -> Result<Attached, SinkError> {
    attach_bridge(main_window, plugins, core::ptr::null_mut(), None)
}

/// Attaches the sinks with the M2 gateway wiring: the SciCompat
/// children's engine-range messages route through the bridge core
/// (the Scintilla gateway) over the application's host services.
///
/// `core` and `host` must outlive the returned [`Attached`] and must
/// not move; the sink state re-derives both on every message (the
/// design's every-dispatch-re-derives-its-state rule).
pub fn attach_bridge(
    main_window: isize,
    plugins: &mut PluginSet,
    core: *mut Bridge,
    host: Option<*mut dyn BridgeHost>,
) -> Result<Attached, SinkError> {
    // 1. Register the SciCompat class once.
    let class = Wndclassexw {
        cb_size: core::mem::size_of::<Wndclassexw>() as u32,
        style: 0,
        lpfn_wnd_proc: Some(scicompat_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: instance(),
        h_icon: core::ptr::null_mut(),
        h_cursor: core::ptr::null_mut(),
        hbr_background: core::ptr::null_mut(),
        lpsz_menu_name: core::ptr::null(),
        lpsz_class_name: SCICOMPAT_CLASS.as_ptr(),
        h_icon_sm: core::ptr::null_mut(),
    };
    // SAFETY: the class mirrors the Win32 structure; the name and
    // instance are valid for this process.
    let class_atom = unsafe { RegisterClassExW(&class) };
    if class_atom == 0 {
        return Err(SinkError::ClassRegistrationFailed);
    }

    // 2. Create the two hidden editor children, with the control
    //    ids the notification headers carry (`idFrom`).
    let create = |parent: isize, control_id: usize| -> Result<isize, SinkError> {
        // SAFETY: the class was just registered in this process; the
        // child is created hidden and zero-sized on the main window.
        // For WS_CHILD windows the menu parameter is the control id.
        let handle = unsafe {
            CreateWindowExW(
                0,
                SCICOMPAT_CLASS.as_ptr(),
                core::ptr::null(),
                WS_CHILD,
                0,
                0,
                0,
                0,
                parent,
                control_id as *mut c_void,
                instance(),
                core::ptr::null_mut(),
            )
        };
        if handle == 0 {
            Err(SinkError::ChildCreationFailed)
        } else {
            Ok(handle)
        }
    };
    let sci_main = create(main_window, 0)?;
    let sci_second = match create(main_window, 1) {
        Ok(handle) => handle,
        Err(error) => {
            // Roll back the first child and the class on failure.
            // SAFETY: both were created by this call.
            unsafe {
                DestroyWindow(sci_main);
                UnregisterClassW(SCICOMPAT_CLASS.as_ptr(), instance());
            }
            return Err(error);
        }
    };

    // 3. Register the children and install the state the procedures
    //    re-derive from. The application sets the pump's view
    //    handles after the attach returns (it owns the bridge core;
    //    the sink never dereferences the caller's pointers).
    let mut registry = SinkRegistry::new();
    debug_assert!(registry.register(sci_main, Target::View(ViewId::Main)));
    debug_assert!(registry.register(sci_second, Target::View(ViewId::Sub)));

    // 4. Subclass the main window.
    let bridge_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize = npp_main_proc;
    // SAFETY: the bridge procedure is a valid window procedure for
    // this window's thread; the previous value is the original.
    let previous =
        unsafe { SetWindowLongPtrW(main_window, GWLP_WNDPROC, bridge_proc as usize as isize) };
    if previous == 0 {
        // SAFETY: rollback of this call's own windows and class.
        unsafe {
            DestroyWindow(sci_second);
            DestroyWindow(sci_main);
            UnregisterClassW(SCICOMPAT_CLASS.as_ptr(), instance());
        }
        return Err(SinkError::SubclassFailed);
    }

    SINK.with(|sink| {
        *sink.borrow_mut() = Some(SinkState {
            plugins: plugins as *mut PluginSet,
            core,
            host,
            registry,
            original_proc: previous,
        });
    });

    Ok(Attached {
        main_window,
        sci_main,
        sci_second,
        original_proc: previous,
    })
}

/// The process instance handle for class registration.
fn instance() -> *mut c_void {
    // SAFETY: null asks for the current executable module's handle,
    // which is valid for the process lifetime.
    unsafe { GetModuleHandleW(core::ptr::null()) }
}

/// The process instance handle, test-facing: the conformance tests
/// register their own window classes for the main window the sink
/// subclasses.
pub fn test_instance() -> *mut c_void {
    instance()
}

/// The subclassed main-window procedure.
///
/// SAFETY: installed by [`attach`] with `SetWindowLongPtrW`; Windows
/// calls it with the window's messages on the window's thread.
unsafe extern "system" fn npp_main_proc(
    window: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    // Snapshot the routing state; the slot is Some between attach and
    // detach on this thread.
    let state = SINK.with(|sink| {
        sink.borrow()
            .as_ref()
            .map(|state| (state.plugins, state.original_proc))
    });
    let Some((plugins_ptr, original_proc)) = state else {
        // Detached or foreign thread: pure default handling.
        // SAFETY: DefWindowProcW is valid for any message.
        return unsafe { DefWindowProcW(window, message, w_param, l_param) };
    };

    if message == WM_COMMAND {
        let id = (w_param & 0xFFFF) as u32;
        if (ID_PLUGINS_CMD..ID_PLUGINS_CMD_DYNAMIC).contains(&id) {
            // The plugin menu range: run the mapped command.
            // SAFETY: the pointer came from attach on this thread and
            // the set outlives the subclass; the call re-derives its
            // access per message.
            let plugins = unsafe { &mut *plugins_ptr };
            if plugins.is_menu_command(id) {
                plugins.run_command(id);
                return TRUE;
            }
            // Unknown id in the range: the reference's failed lookup
            // falls through to the default path.
        } else if (ID_PLUGINS_CMD_DYNAMIC..DYNAMIC_RANGE_END).contains(&id) {
            // The dynamic range: relay to every plugin's messageProc;
            // the allocating plugin handles its own ids.
            // SAFETY: as above.
            let plugins = unsafe { &mut *plugins_ptr };
            plugins.relay_message(message, w_param, l_param);
            return TRUE;
        }
    }

    // Default path: original procedure, then the relay, and the
    // original result wins.
    // SAFETY: the procedure value came from SetWindowLongPtrW for this
    // window; CallWindowProcW is the documented way to invoke it.
    let result = unsafe { CallWindowProcW(original_proc, window, message, w_param, l_param) };
    // SAFETY: as the menu-range case.
    let plugins = unsafe { &mut *plugins_ptr };
    plugins.relay_message(message, w_param, l_param);
    result
}

/// The SciCompat editor-child procedure: engine-range messages
/// route through the Scintilla gateway (the live-state mirror, the
/// engine, the patches, the notification pump); everything else
/// takes the default path — the same M1 behavior for
/// window-manager traffic (upstream Scintilla's window answers
/// nothing to `WM_GETTEXT` either).
///
/// SAFETY: registered by [`attach`] as the class procedure; Windows
/// calls it with the child windows' messages.
unsafe extern "system" fn scicompat_proc(
    window: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    // Snapshot the routing state; the slot is Some between attach
    // and detach on this thread.
    let state = SINK.with(|sink| {
        sink.borrow().as_ref().map(|state| {
            (
                state.plugins,
                state.core,
                state.host,
                state.registry.target(window),
            )
        })
    });
    let Some((plugins, core, host, target)) = state else {
        // Detached or foreign thread: pure default handling.
        // SAFETY: DefWindowProcW is valid for any message.
        return unsafe { DefWindowProcW(window, message, w_param, l_param) };
    };

    // The M2 wiring routes the engine's message space through the
    // gateway when the core and host are attached.
    if !core.is_null()
        && let Some(host) = host
        && crate::sci::win::routeable(message)
        && let Some(view) = crate::sci::win::view_of(target)
    {
        // SAFETY: the pointers are the sink state's, live and
        // unaliased for this dispatch (the re-derivation rule).
        return unsafe {
            crate::sci::win::route(core, host, plugins, view, message, w_param, l_param)
        };
    }

    // SAFETY: DefWindowProcW is valid for any message.
    unsafe { DefWindowProcW(window, message, w_param, l_param) }
}
