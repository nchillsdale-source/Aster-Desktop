//! Check real theme pixels next to and inside the label button. GTK can
//! add a hover surface even when the outer tab already shows selection.
use super::*;

#[test]
#[ignore = "requires the private Wayland compositor"]
fn tab_hover_is_one_surface() {
    // Each test is a new process on the same private Wayland seat. Use a
    // separate first-run profile from the walkthrough, which also writes
    // a workspace index and the last viewed folder.
    let folder = sample_at("/case/fixture/lumen-tabs", "Northlight");
    gtk::init().unwrap();
    styles();
    let browser = Browser::open(None, folder.clone());
    ready(&browser);
    browser.new_tab(folder.join("src"));
    ready(&browser);
    for (index, tab) in browser.view.tabs.children().into_iter().enumerate() {
        let row = tab.downcast::<gtk::Box>().unwrap();
        let target = row.children()[0].clone();
        assert_eq!(row.style_context().has_class("selected"), index == 1);
        target.set_state_flags(gtk::StateFlags::PRELIGHT, false);
        pump(180);
        assert!(row.style_context().has_class("pointed"));
        let (w, h) = (row.allocated_width(), row.allocated_height());
        let mut image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).unwrap();
        {
            let cr = cairo::Context::new(&image).unwrap();
            row.draw(&cr);
        }
        let stride = image.stride() as usize;
        let pixels = image.data().unwrap();
        // The text button has horizontal padding. Its leftmost padding
        // pixel and the outer box's matching pixel must have one fill.
        let middle = (h / 2) as usize * stride;
        let (left, _) = target.translate_coordinates(&row, 0, 0).unwrap();
        let inside = middle + (left as usize + 5) * 4;
        let outside = middle + 4;
        assert_eq!(&pixels[inside..inside + 4], &pixels[outside..outside + 4]);
        assert!(pixels[inside + 3] > 200);
        if index == 1 {
            capture(&browser, "tab-hover");
        }
        target.unset_state_flags(gtk::StateFlags::PRELIGHT);
    }
    browser.window.upgrade().unwrap().close();
    pump(120);
}
