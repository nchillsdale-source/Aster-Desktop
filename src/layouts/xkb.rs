//! Ask the same XKB implementation used by Wayland to compile the proposed
//! groups *before* exposing them to the compositor. No subprocess or new
//! mandatory library. The validator only resolves system keyboard data.
use super::{config::Config, Result};
use libloading::Library;
use std::ffi::{c_char, c_int, c_uint, c_void, CString};

const LIB: &str = "Install libxkbcommon and the system keyboard data to validate layouts.";
const INVALID: &str =
    "XKB could not compile these layouts. Check the chosen variants. No file changed.";
type Handle = *mut c_void;

#[repr(C)]
struct Names {
    rules: *const c_char,
    model: *const c_char,
    layout: *const c_char,
    variant: *const c_char,
    options: *const c_char,
}

pub(super) fn check(config: &Config) -> Result<()> {
    let (layouts, variants, options) = config.names();
    let string = |s: &str| CString::new(s).map_err(|_| INVALID);
    let entries = [
        string(&config.rules)?,
        string(&config.model)?,
        string(&layouts)?,
        string(&variants)?,
        string(&options)?,
    ];
    let names = Names {
        rules: entries[0].as_ptr(),
        model: entries[1].as_ptr(),
        layout: entries[2].as_ptr(),
        variant: entries[3].as_ptr(),
        options: entries[4].as_ptr(),
    };
    // SAFETY: these symbols use the ABI and struct order in xkbcommon.h.
    // All fallible symbol lookups happen before acquiring either handle.
    // The strings and library stay alive through both final unrefs. The
    // keymap is private to this worker and handles never enter GTK.
    unsafe {
        let lib = Library::new("libxkbcommon.so.0").map_err(|_| LIB)?;
        let create = lib
            .get::<unsafe extern "C" fn(c_uint) -> Handle>(b"xkb_context_new")
            .map_err(|_| LIB)?;
        let include = lib
            .get::<unsafe extern "C" fn(Handle, *const c_char) -> c_int>(
                b"xkb_context_include_path_append",
            )
            .map_err(|_| LIB)?;
        let release = lib
            .get::<unsafe extern "C" fn(Handle)>(b"xkb_context_unref")
            .map_err(|_| LIB)?;
        let compile = lib
            .get::<unsafe extern "C" fn(Handle, *const Names, c_uint) -> Handle>(
                b"xkb_keymap_new_from_names",
            )
            .map_err(|_| LIB)?;
        let count = lib
            .get::<unsafe extern "C" fn(Handle) -> c_uint>(b"xkb_keymap_num_layouts")
            .map_err(|_| LIB)?;
        let drop_map = lib
            .get::<unsafe extern "C" fn(Handle)>(b"xkb_keymap_unref")
            .map_err(|_| LIB)?;
        // XKB_CONTEXT_NO_DEFAULT_INCLUDES | XKB_CONTEXT_NO_ENVIRONMENT_NAMES.
        let context = create(1 | 2);
        if context.is_null() {
            return Err(LIB);
        }
        let result = if include(context, c"/usr/share/X11/xkb".as_ptr()) == 0 {
            Err(LIB)
        } else {
            let map = compile(context, &names, 0);
            if map.is_null() {
                Err(INVALID)
            } else {
                let groups = count(map);
                drop_map(map);
                if groups as usize == config.groups.len() {
                    Ok(())
                } else {
                    Err(INVALID)
                }
            }
        };
        release(context);
        result
    }
}
