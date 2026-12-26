//! Minimal GTK 3 VTE adapter. VTE owns the PTY, child watch, escape parser,
//! selection and rendering. Keeping the native boundary here means callers
//! never touch raw pointers, manage process IDs or shell-quote a command.
//!
//! These signatures follow VTE's 2.91 ABI. The GTK 4 library is a different
//! ABI even though many of its exported symbols have the same names.

use glib::translate::{from_glib_full, from_glib_none, ToGlibPtr};
use std::cell::Cell;
use std::ffi::{c_char, c_int, c_long, c_void, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::rc::Rc;

// VteTerminal is a GtkWidget subclass. Its address, and the address of its
// GtkWidget base, are identical. Keep the concrete instance private here.
type View = *mut gtk::ffi::GtkWidget;
type Started = unsafe extern "C" fn(View, glib::ffi::GPid, *mut glib::ffi::GError, *mut c_void);

#[link(name = "libvte-2.91.so.0", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn vte_terminal_new() -> View;
    fn vte_terminal_set_font(view: View, font: *const pango::ffi::PangoFontDescription);
    fn vte_terminal_set_clear_background(view: View, enabled: c_int);
    fn vte_terminal_set_colors(
        view: View,
        text: *const gdk::ffi::GdkRGBA,
        background: *const gdk::ffi::GdkRGBA,
        palette: *const gdk::ffi::GdkRGBA,
        count: usize,
    );
    fn vte_terminal_set_audible_bell(view: View, enabled: c_int);
    fn vte_terminal_set_scrollback_lines(view: View, lines: c_long);
    fn vte_terminal_get_has_selection(view: View) -> c_int;
    fn vte_terminal_get_text_selected(view: View, format: c_int) -> *mut c_char;
    fn vte_terminal_get_cursor_position(view: View, column: *mut c_long, row: *mut c_long);
    fn vte_terminal_get_text_range_format(
        view: View,
        format: c_int,
        start_row: c_long,
        start_column: c_long,
        end_row: c_long,
        end_column: c_long,
        length: *mut usize,
    ) -> *mut c_char;
    fn vte_terminal_copy_clipboard_format(view: View, format: c_int);
    fn vte_terminal_paste_clipboard(view: View);
    fn vte_terminal_get_pty(view: View) -> *mut c_void;
    fn vte_pty_get_fd(pty: *mut c_void) -> c_int;
    fn vte_terminal_feed(view: View, data: *const c_char, length: isize);
    fn vte_terminal_spawn_async(
        view: View,
        pty_flags: c_int,
        working_directory: *const c_char,
        argv: *mut *mut c_char,
        envv: *mut *mut c_char,
        spawn_flags: glib::ffi::GSpawnFlags,
        child_setup: glib::ffi::GSpawnChildSetupFunc,
        child_setup_data: *mut c_void,
        child_setup_destroy: glib::ffi::GDestroyNotify,
        timeout: c_int,
        cancellable: *mut gio::ffi::GCancellable,
        callback: Started,
        user_data: *mut c_void,
    );
}

/// Only the spawn callback writes this value. A failed tab stays visible with
/// a diagnostic and can be closed without a misleading "running jobs" alert.
#[derive(Clone, Copy)]
enum Status {
    Starting,
    Running(libc::pid_t),
    Failed,
}

#[derive(Clone)]
pub(super) struct Shell {
    view: gtk::Widget,
    status: Rc<Cell<Status>>,
}

impl Shell {
    pub(super) fn new(font: &pango::FontDescription) -> Self {
        assert!(gtk::is_initialized_main_thread());

        // Match the surrounding panel. Supplying the base ANSI palette keeps
        // low-contrast defaults such as dark blue legible on the dark canvas.
        let text = gdk::RGBA::parse("#f6f6f7").unwrap();
        let background = gdk::RGBA::parse("#151820").unwrap();
        let palette = [
            "#292e39", "#ff878e", "#9ad9ac", "#f5cf89", "#89bafa", "#ceacf8", "#87d9dd", "#d4d8e2",
            "#80899b", "#ffabb0", "#b7edc6", "#ffe2ac", "#b3d3ff", "#e3cdff", "#aff0f3", "#ffffff",
        ]
        .map(|hex| gdk::RGBA::parse(hex).unwrap());
        // SAFETY: Like gtk-rs's own constructors, from_glib_none sinks the new
        // widget's floating reference. VTE copies the font and RGBA values
        // during these calls. The palette is a contiguous array of GdkRGBA.
        let view = unsafe {
            let raw = vte_terminal_new();
            vte_terminal_set_font(raw, font.to_glib_none().0);
            // The notebook paints one backdrop behind the entire page, even
            // in the margins. VTE still needs the logical background color
            // for inverse text and programs with explicit ANSI cell colors.
            vte_terminal_set_clear_background(raw, 0);
            vte_terminal_set_colors(
                raw,
                text.to_glib_none().0,
                background.to_glib_none().0,
                palette.as_ptr().cast(),
                palette.len(),
            );
            vte_terminal_set_audible_bell(raw, 0);
            vte_terminal_set_scrollback_lines(raw, 5_000);
            from_glib_none(raw)
        };
        Self {
            view,
            status: Rc::new(Cell::new(Status::Starting)),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Widget {
        &self.view
    }

    pub(super) fn set_font(&self, font: &pango::FontDescription) {
        // SAFETY: The view is a live VteTerminal. VTE copies the description
        // synchronously and updates the existing PTY's rows and columns.
        unsafe { vte_terminal_set_font(self.view.to_glib_none().0, font.to_glib_none().0) }
    }

    pub(super) fn spawn(&self, directory: Option<&Path>) {
        // VTE can fall back to the home directory if chdir fails. Catch a
        // missing, invalid or inaccessible project before requesting a PTY.
        // Never put an untrusted path or OS error into the terminal parser.
        let Some(directory) = directory.and_then(working_directory) else {
            self.status.set(Status::Failed);
            let message = b"Cannot enter the starting folder. Check the path and permissions, then open a new tab.\r\n";
            // SAFETY: This view is a live VTE, and feed copies the bytes.
            unsafe {
                vte_terminal_feed(
                    self.view.to_glib_none().0,
                    message.as_ptr().cast(),
                    message.len() as isize,
                );
            }
            return;
        };
        // Pass a single executable as argv[0]. Never interpret environment
        // variables, paths or terminal output as shell command strings.
        let program = std::env::var_os("SHELL")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
            .unwrap_or_else(|| PathBuf::from("/bin/sh"));
        let program = CString::new(program.as_os_str().as_bytes()).unwrap();
        let mut argv = [program.as_ptr().cast_mut(), null_mut()];

        // SAFETY: VTE copies the working directory and nul-terminated argv
        // before returning. It invokes started once on the GTK thread, even
        // if the tab closes during startup. Only the state cell crosses the
        // callback boundary, so the asynchronous task cannot retain the UI.
        unsafe {
            vte_terminal_spawn_async(
                self.view.to_glib_none().0,
                0, // VTE_PTY_DEFAULT
                directory.as_ptr(),
                argv.as_mut_ptr(),
                null_mut(), // Inherit the desktop environment.
                0,          // G_SPAWN_DEFAULT
                None,
                null_mut(),
                None,
                -1, // VTE's default startup timeout
                null_mut(),
                started,
                Rc::into_raw(self.status.clone()).cast_mut().cast(),
            );
        }
    }

    pub(super) fn has_process(&self) -> bool {
        !matches!(self.status.get(), Status::Failed)
    }

    /// Distinguish a normal shell prompt from a foreground job such as an
    /// editor. Background jobs and programs that replace the shell can share
    /// its group. A foreground group check cannot detect every running job.
    pub(super) fn confirm_close(&self) -> bool {
        match self.status.get() {
            Status::Starting | Status::Failed => false,
            Status::Running(shell) => {
                // SAFETY: VTE lends us the PTY and fd. We only query the
                // foreground group in this turn of the main loop. An unknown
                // foreground group (-1) also triggers confirmation.
                unsafe {
                    let pty = vte_terminal_get_pty(self.view.to_glib_none().0);
                    !pty.is_null() && libc::tcgetpgrp(vte_pty_get_fd(pty)) != shell
                }
            }
        }
    }

    pub(super) fn has_selection(&self) -> bool {
        // SAFETY: This widget is a live VteTerminal on its GTK thread.
        unsafe { vte_terminal_get_has_selection(self.view.to_glib_none().0) != 0 }
    }

    /// Read rendered plain text once, on a user gesture. No PTY taps, shell
    /// hooks, clipboard changes or background monitoring are involved.
    pub(super) fn diagnostic_text(&self, allow_recent: bool) -> String {
        const TEXT: c_int = 1; // VTE_FORMAT_TEXT
        let view = self.view.to_glib_none().0;
        // SAFETY: Both text getters return a newly allocated UTF-8 string
        // (or NULL). VTE uses absolute buffer rows for both calls, including
        // soft wraps. The optional byte length is not needed for plain text.
        let text = unsafe {
            if self.has_selection() {
                vte_terminal_get_text_selected(view, TEXT)
            } else if allow_recent {
                let (mut col, mut row) = (0, 0);
                vte_terminal_get_cursor_position(view, &mut col, &mut row);
                vte_terminal_get_text_range_format(
                    view,
                    TEXT,
                    (row - 23).max(0),
                    0,
                    row,
                    col,
                    null_mut(),
                )
            } else {
                return String::new();
            }
        };
        if text.is_null() {
            return String::new();
        }
        // SAFETY: Transfer full, so GString releases the allocation exactly once.
        let text: glib::GString = unsafe { from_glib_full(text) };
        super::troubleshoot::excerpt(&text)
    }

    pub(super) fn copy_selection(&self) {
        // SAFETY: self.view is always the live VteTerminal from new().
        unsafe {
            let view = self.view.to_glib_none().0;
            if vte_terminal_get_has_selection(view) != 0 {
                vte_terminal_copy_clipboard_format(view, 1); // VTE_FORMAT_TEXT
            }
        }
    }

    pub(super) fn paste(&self) {
        // SAFETY: VTE owns the clipboard request, including bracketed paste.
        unsafe { vte_terminal_paste_clipboard(self.view.to_glib_none().0) }
    }
}

/// Keep arbitrary Unix filename bytes intact. VTE receives the directory
/// separately from argv, so spaces, quotes and shell syntax remain literal.
pub(super) fn working_directory(path: &Path) -> Option<CString> {
    if !path.is_absolute() || !path.is_dir() {
        return None;
    }
    let directory = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: access borrows a valid NUL-terminated path synchronously. A
    // directory needs search permission for the child to enter it.
    (unsafe { libc::access(directory.as_ptr(), libc::X_OK) } == 0).then_some(directory)
}

/// VTE can pass NULL for a tab that the user closed while it was starting.
/// In that case VTE also handles the orphaned child. Never use the callback
/// as a reason to create or retain a second child watch.
unsafe extern "C" fn started(
    view: View,
    pid: glib::ffi::GPid,
    error: *mut glib::ffi::GError,
    data: *mut c_void,
) {
    // SAFETY: This balances the one Rc::into_raw in Shell::spawn.
    let status = unsafe { Rc::from_raw(data.cast::<Cell<Status>>()) };
    if error.is_null() && pid > 0 {
        status.set(Status::Running(pid));
    } else {
        status.set(Status::Failed);
        if !view.is_null() {
            // Only feed fixed text to the parser. Error messages can contain
            // control sequences from the executable path or environment.
            let message = b"Unable to start a shell. Check $SHELL and the starting folder.\r\n";
            // SAFETY: The live view is borrowed by VTE for this callback.
            unsafe { vte_terminal_feed(view, message.as_ptr().cast(), message.len() as isize) }
        }
    }
}

// Keep synthetic input and screen inspection out of the desktop binary.
// These are only used by the opt-in test in tests.rs.
#[cfg(test)]
impl Shell {
    /// Inspect only our private test child. A parked view can defer parsing
    /// or painting output until it is mounted back in the notebook.
    pub(super) fn test_directory(&self) -> Option<PathBuf> {
        let Status::Running(pid) = self.status.get() else {
            return None;
        };
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }

    pub(super) fn font(&self) -> pango::FontDescription {
        unsafe extern "C" {
            fn vte_terminal_get_font(view: View) -> *const pango::ffi::PangoFontDescription;
        }
        // SAFETY: VTE lends a description owned by this view. Copy it while
        // still on the GTK thread, before another settings change.
        unsafe { from_glib_none(vte_terminal_get_font(self.view.to_glib_none().0)) }
    }

    pub(super) fn ready(&self) -> bool {
        matches!(self.status.get(), Status::Running(_))
    }

    pub(super) fn select_test_text(&self) {
        unsafe extern "C" {
            fn vte_terminal_select_all(view: View);
        }
        // SAFETY: The disposable shell owns this VTE on the GTK thread.
        unsafe { vte_terminal_select_all(self.view.to_glib_none().0) };
        assert!(self.has_selection());
    }

    pub(super) fn send_test_input(&self, input: &str) {
        unsafe extern "C" {
            fn vte_terminal_feed_child(view: View, text: *const c_char, length: isize);
        }
        // SAFETY: VTE copies the given number of bytes during this call.
        unsafe {
            vte_terminal_feed_child(
                self.view.to_glib_none().0,
                input.as_ptr().cast(),
                input.len() as isize,
            )
        }
    }

    pub(super) fn test_text(&self) -> glib::GString {
        // Keep tests on the same GTK 3 VTE 0.72 baseline as the desktop.
        // This plain-text getter reads the visible rows, including when the
        // viewport is scrolled away from the cursor. Since 0.76 VTE forwards
        // this exact call to get_text_format(VTE_FORMAT_TEXT).
        unsafe extern "C" {
            fn vte_terminal_get_text(
                view: View,
                selected: Option<unsafe extern "C" fn(View, c_long, c_long, *mut c_void) -> c_int>,
                data: *mut c_void,
                attributes: *mut glib::ffi::GArray,
            ) -> *mut c_char;
        }
        // SAFETY: The test owns the live VTE. VTE requires NULL for the
        // callback and attributes, and transfers the returned UTF-8 buffer.
        let text = unsafe {
            vte_terminal_get_text(self.view.to_glib_none().0, None, null_mut(), null_mut())
        };
        assert!(!text.is_null(), "VTE failed to read the test viewport");
        // SAFETY: Transfer full, checked above.
        unsafe { from_glib_full(text) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn working_directories_are_literal_absolute_and_accessible() {
        let parent = tempfile::tempdir().unwrap();
        // Unix paths can contain bytes which are not valid UTF-8. Preserve
        // them as bytes for VTE instead of building a display string.
        let raw = std::ffi::OsString::from_vec(b"quoted 'folder' ; $() \xff".to_vec());
        let project = parent.path().join(raw);
        std::fs::create_dir(&project).unwrap();
        assert_eq!(
            working_directory(&project).unwrap().as_bytes(),
            project.as_os_str().as_bytes()
        );
        let file = parent.path().join("file");
        std::fs::write(&file, b"data").unwrap();
        for invalid in [
            Path::new("."),
            &file,
            &parent.path().join("missing"),
            &parent.path().join("bad\0folder"),
        ] {
            assert!(working_directory(invalid).is_none());
        }
    }
}
