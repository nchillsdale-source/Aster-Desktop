//! Confirm the device of the current GTK context. GTK's GL version and
//! GL_RENDERER are insufficient on their own (Mesa can provide both in
//! software). Require EGL device extensions and a concrete DRM node that
//! agrees with Aster's KMS renderer. No device opening, drawing or polling.
use super::{c_char, c_void, ptr, CStr, Library};

pub(crate) fn valid_node(name: &str) -> bool {
    let (digits, render) = if let Some(n) = name.strip_prefix("renderD") {
        (n, true)
    } else if let Some(n) = name.strip_prefix("card") {
        (n, false)
    } else {
        return false;
    };
    !digits.is_empty()
        && digits.len() <= 7
        && (!digits.starts_with('0') || digits.len() == 1)
        && digits.bytes().all(|n| n.is_ascii_digit())
        && digits.parse::<u32>().is_ok_and(|n| {
            if render {
                (128..=1_048_575).contains(&n)
            } else {
                n < 64
            }
        })
}

fn has(extensions: &str, wanted: &str) -> bool {
    extensions.split_ascii_whitespace().any(|s| s == wanted)
}

fn matches_device(expected: &str, path: &str) -> bool {
    let Some(actual) = path.strip_prefix("/dev/dri/").filter(|n| valid_node(n)) else {
        return false;
    };
    if !valid_node(expected) {
        return false;
    }
    if expected == actual {
        return true;
    }
    // Some EGL drivers only report the card node for a DRM render node.
    // Never assume that their indices correspond on a hybrid machine.
    if expected.starts_with("card") == actual.starts_with("card") {
        return false;
    }
    let device = |node: &str| std::fs::canonicalize(format!("/sys/class/drm/{node}/device"));
    matches!((device(expected), device(actual)), (Ok(a), Ok(b)) if a == b)
}

pub(super) fn verified(expected: &str) -> bool {
    valid_node(expected) && query(expected) == Some(true)
}

fn query(expected: &str) -> Option<bool> {
    type Handle = *mut c_void;
    type Current = unsafe extern "C" fn() -> Handle;
    type QueryString = unsafe extern "C" fn(Handle, i32) -> *const c_char;
    type QueryAttribute = unsafe extern "C" fn(Handle, i32, *mut isize) -> u32;
    type Proc = unsafe extern "C" fn();
    type GetProc = unsafe extern "C" fn(*const c_char) -> Option<Proc>;

    const EGL_EXTENSIONS: i32 = 0x3055;
    const EGL_DEVICE_EXT: i32 = 0x322c;
    const EGL_DRM_DEVICE_FILE_EXT: i32 = 0x3233;
    const EGL_DRM_RENDER_NODE_FILE_EXT: i32 = 0x3377;

    // SAFETY: These fixed signatures, handles, constants and attributes
    // are the EGL client ABI from egl.h and eglext.h (EGL_EXT_device_query,
    // EGL_EXT_device_drm and EGL_EXT_device_drm_render_node). GTK owns the
    // current display. The library outlives every call and borrowed C string.
    // Client extension functions are resolved only if advertised and non-null.
    unsafe {
        let egl = Library::new("libEGL.so.1").ok()?;
        let current = egl.get::<Current>(b"eglGetCurrentDisplay\0").ok()?;
        let display = current();
        if display.is_null() {
            return None;
        }
        let string = egl.get::<QueryString>(b"eglQueryString\0").ok()?;
        let client = string(ptr::null_mut(), EGL_EXTENSIONS);
        if client.is_null() {
            return None;
        }
        let client = CStr::from_ptr(client).to_str().ok()?;
        if !has(client, "EGL_EXT_device_query") && !has(client, "EGL_EXT_device_base") {
            return None;
        }
        let get = egl.get::<GetProc>(b"eglGetProcAddress\0").ok()?;
        let attribute =
            std::mem::transmute::<Proc, QueryAttribute>(get(c"eglQueryDisplayAttribEXT".as_ptr())?);
        let string =
            std::mem::transmute::<Proc, QueryString>(get(c"eglQueryDeviceStringEXT".as_ptr())?);
        let mut device = 0isize;
        if attribute(display, EGL_DEVICE_EXT, &mut device) != 1 || device == 0 {
            return None;
        }
        let read = |attr| {
            let value = string(device as Handle, attr);
            if value.is_null() {
                return None;
            }
            CStr::from_ptr(value).to_str().ok()
        };
        let capabilities = read(EGL_EXTENSIONS)?;
        if has(capabilities, "EGL_MESA_device_software") {
            return Some(false);
        }
        // Prefer the driver's explicit render node over a secondary card.
        let node = if has(capabilities, "EGL_EXT_device_drm_render_node") {
            read(EGL_DRM_RENDER_NODE_FILE_EXT)?
        } else if has(capabilities, "EGL_EXT_device_drm") {
            read(EGL_DRM_DEVICE_FILE_EXT)?
        } else {
            return None;
        };
        Some(matches_device(expected, node))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drm_nodes_are_canonical_basenames_not_driver_descriptions_or_paths() {
        for name in [
            "card0",
            "card32",
            "renderD128",
            "renderD129",
            "renderD1048575",
        ] {
            assert!(valid_node(name));
            assert!(matches_device(name, &format!("/dev/dri/{name}")));
        }
        for name in [
            "",
            "card",
            "card+0",
            "card01",
            "card128",
            "card0\n",
            "renderD00128",
            "llvmpipe",
            "../card0",
            "/dev/dri/renderD128",
            "renderD128/device",
            "renderD127",
            "renderD1048576",
            "renderD۱۲۸",
            "renderD-128",
        ] {
            assert!(!valid_node(name), "{name:?}");
        }
        assert!(!matches_device("renderD128", "/dev/dri/renderD129"));
        assert!(!matches_device("card1", "/tmp/card1"));
        assert!(!has("EGL_EXT_device_drm_render_node", "EGL_EXT_device_drm"));
        assert!(has("EGL_A EGL_EXT_device_drm EGL_B", "EGL_EXT_device_drm"));
    }
}
