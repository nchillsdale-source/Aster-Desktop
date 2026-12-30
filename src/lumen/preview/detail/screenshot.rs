//! A Print Screen capture enters the editor directly from memory. Neither
//! the PNG encoder nor the clipboard runs until the user requests an export.
use super::{
    editor::{Editor, Origin},
    plan::Image,
    *,
};
use std::path::PathBuf;

const SINGLE_ROW: i32 = 1080;

/// Keep the editing and export controls on one line on a desktop. On
/// narrow screens give the brush and the translated labels their own row.
pub(super) fn arrange(
    window: &gtk::Window,
    body: &gtk::Box,
    tools: &gtk::Box,
    controls: &gtk::Stack,
    resolution: &gtk::Label,
) {
    let strip = ui::vbox(0);
    strip.style_context().add_class("lumen-screen-bar");
    body.remove(tools);
    tools.set_valign(gtk::Align::Center);
    controls.set_valign(gtk::Align::Center);
    strip.pack_start(tools, true, true, 0);
    strip.add(controls);
    // Keep the horizontal toolbar's minimum width out of the compositor's
    // restore bounds. Reflow against the actual viewport instead of the
    // inflated child allocation when exiting fullscreen or snapping.
    let viewport = ui::scroller();
    viewport.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
    viewport.set_kinetic_scrolling(false);
    viewport.set_min_content_width(530);
    viewport.add(&strip);
    body.add(&viewport);
    body.reorder_child(&viewport, 0);
    let fit = glib::clone!(@weak tools, @weak resolution => move |strip: &gtk::Box, width: i32| {
        let wide = width >= SINGLE_ROW;
        if wide == (strip.orientation() == gtk::Orientation::Horizontal) { return; }
        strip.set_orientation(if wide { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
        strip.reorder_child(&tools, if wide { 1 } else { 0 });
        resolution.set_xalign(if wide { 0.5 } else { 0. });
    });
    fit(&strip, window.default_size().0);
    viewport.connect_size_allocate(move |_, area| fit(&strip, area.width()));
}

/// Match the native capture limits before handing pixel geometry to GTK.
fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Option<Image> {
    if !(1..=16_384).contains(&width)
        || !(1..=16_384).contains(&height)
        || width * height > 33_554_432
        || rgba.len() != (width * height * 4) as usize
    {
        return None;
    }
    Some(Image::new(decode::Pixels {
        width: width as i32,
        height: height as i32,
        channels: 4,
        data: rgba,
    }))
}

pub(crate) fn review_screenshot(
    parent: &gtk::Window,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    folder: PathBuf,
    finished: impl FnOnce(Option<PathBuf>) + 'static,
) -> gtk::Window {
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    let title = tr("Screenshot");
    let width_hint = width.clamp(620, 1280) as i32;
    let image_height =
        (u64::from(height) * width_hint as u64 / u64::from(width.max(1))).clamp(230, 710) as i32;
    let height_hint = image_height + if width_hint >= SINGLE_ROW { 60 } else { 108 };
    view::modal(
        &window,
        parent,
        title,
        "aster-capture",
        (width_hint, height_hint),
    );
    window.style_context().add_class("aster-screenshot-review");
    ui::accessible_name(&window, title);
    let token = Cancel::default();
    let saved = Rc::new(Cell::new(None));
    let completion = Cell::new(Some(finished));
    window.connect_destroy(glib::clone!(@strong token, @strong saved => move |_| {
        token.stop();
        if let Some(done) = completion.take() { done(saved.take()); }
    }));
    if let Some(source) = from_rgba(width, height, rgba) {
        let Viewer {
            body,
            tools,
            resolution,
            view,
        } = Viewer::new(&window, &source.pixbuf());
        if view.frame.borrow().is_some() {
            let name = glib::DateTime::now_local()
                .and_then(|now| now.format("Screenshot_%Y-%m-%d_%H-%M-%S.png"))
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "Screenshot.png".to_owned());
            let editor = Editor::new(
                &window,
                &view,
                &resolution,
                folder.join(name),
                Origin::Capture(saved),
                source,
                token,
            );
            editor.install(&window, &tools, &body);
            window.show_all();
            window.present();
            return window;
        }
        window.remove(&body);
    }
    // Never offer Save or Copy if there is no corresponding visible image.
    let body = ui::vbox(16);
    body.set_border_width(18);
    body.add(&ui::paragraph(
        tr("Could not display this screenshot."),
        "warning",
    ));
    let close = ui::button(tr("Close"), "secondary");
    close.set_halign(gtk::Align::End);
    close.connect_clicked(glib::clone!(@weak window => move |_| window.close()));
    body.add(&close);
    window.set_default_size(370, -1);
    window.add(&body);
    window.show_all();
    window.present();
    window
}

/// Offer only a lossless copy. The explicit PNG stays available for paste
/// after the review window closes, independent of later edits in that window.
pub(super) fn copy(bytes: Vec<u8>) -> bool {
    let board = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
    let targets = [gtk::TargetEntry::new(
        "image/png",
        gtk::TargetFlags::empty(),
        0,
    )];
    board.set_with_data(&targets, move |_, selection, _| {
        selection.set(&selection.target(), 8, &bytes);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_incomplete_or_unbounded_screenshots() {
        assert!(from_rgba(u32::MAX, u32::MAX, vec![]).is_none());
        assert!(from_rgba(0, 2, vec![]).is_none());
        assert!(from_rgba(1, 1, vec![0; 3]).is_none());
        assert!(from_rgba(1, 1, vec![0; 5]).is_none());
        assert!(from_rgba(1, 1, vec![0, 255, 128, 255]).is_some());
    }
}
