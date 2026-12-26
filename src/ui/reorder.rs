//! A local GTK gesture works on a layer-shell panel and on a normal window.
//! It never exports app IDs or private clipboard contents over Wayland DnD.
use gtk::prelude::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// A on C moves A to C's former index, keeping every other pair ordered.
pub(crate) fn relocate<K: Eq>(order: &mut Vec<K>, from: &K, to: &K) -> bool {
    let (Some(i), Some(j)) = (
        order.iter().position(|k| k == from),
        order.iter().position(|k| k == to),
    ) else {
        return false;
    };
    if i == j {
        return false;
    }
    let key = order.remove(i);
    order.insert(j, key);
    true
}

/// GTK keeps offscreen buttons mapped while scrolling the strip. A clipped
/// button can have the same screen coordinates as an arrow or tray icon,
/// so check the viewport too. Tray buttons themselves have no viewport.
pub(crate) fn hit(source: &impl IsA<gtk::Widget>, target: &gtk::Widget, x: i32, y: i32) -> bool {
    let contains = |widget: &gtk::Widget| {
        source
            .translate_coordinates(widget, x, y)
            .is_some_and(|(tx, ty)| {
                (0..widget.allocated_width()).contains(&tx)
                    && (0..widget.allocated_height()).contains(&ty)
            })
    };
    target.is_mapped()
        && contains(target)
        && target
            .ancestor(gtk::Viewport::static_type())
            .as_ref()
            .is_none_or(contains)
}

/// Snapshot the targets at threshold crossing. Hold weak references to the
/// widgets in case a workspace, app or preference changes during the drag.
/// The revision guard also protects the deferred commit after button-up.
pub(crate) fn bind<K: Clone + 'static>(
    source: &gtk::Button,
    revision: Rc<Cell<u64>>,
    targets: impl Fn() -> Vec<(K, gtk::Widget)> + 'static,
    commit: impl Fn(K) + 'static,
) {
    let gesture = gtk::GestureDrag::new(source);
    gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    gesture.set_button(1);
    let epoch = Rc::new(Cell::new(0));
    let origin = Rc::new(Cell::new((0., 0.)));
    let candidates = Rc::new(RefCell::new(Vec::new()));
    let active = Rc::new(Cell::new(false));
    let commit = Rc::new(commit);
    let clear = glib::clone!(@weak source, @strong candidates, @strong active => move || {
        active.set(false);
        source.style_context().remove_class("task-moving");
        for (_, weak) in candidates.take() {
            let weak: glib::WeakRef<gtk::Widget> = weak;
            if let Some(widget) = weak.upgrade() { widget.style_context().remove_class("task-drop"); }
        }
    });
    gesture.connect_drag_begin(
        glib::clone!(@strong epoch, @strong revision, @strong origin => move |_, x, y| {
            epoch.set(revision.get());
            origin.set((x, y));
        }),
    );
    let point = move |dx: f64, dy: f64| {
        let (x, y) = origin.get();
        ((x + dx).round() as i32, (y + dy).round() as i32)
    };
    gesture.connect_drag_update(glib::clone!(@weak source, @strong revision, @strong epoch, @strong active, @strong candidates, @strong clear, @strong point => move |drag, dx, dy| {
        if epoch.get() != revision.get() { clear(); return; }
        if !active.get() {
            if !source.drag_check_threshold(0, 0, dx.round() as i32, dy.round() as i32) { return; }
            drag.set_state(gtk::EventSequenceState::Claimed);
            active.set(true);
            source.style_context().add_class("task-moving");
            candidates.replace(targets().into_iter().filter(|(_,widget)| widget.is_mapped())
                .map(|(key,widget)| (key, widget.downgrade())).collect());
        }
        let (x, y) = point(dx, dy);
        for (_, weak) in candidates.borrow().iter() {
            let Some(target) = weak.upgrade() else { continue };
            let over = hit(&source, &target, x, y);
            if over { target.style_context().add_class("task-drop"); }
            else { target.style_context().remove_class("task-drop"); }
        }
    }));
    gesture.connect_drag_end(glib::clone!(@weak source, @strong clear, @strong revision, @strong epoch => move |_, dx, dy| {
        // An offset, scroll or resize can change after the last motion
        // event. Highlights are visual feedback, never the drop authority.
        let (x, y) = point(dx, dy);
        let dest = candidates.borrow().iter().find_map(|(key, weak)| {
            let widget = weak.upgrade()?;
            hit(&source, &widget, x, y).then(|| key.clone())
        });
        clear();
        let expected = epoch.get();
        if let Some(key) = dest {
            // Finish dispatching the release before rebuilding the strip.
            glib::idle_add_local_once(glib::clone!(@weak source, @strong revision, @strong commit => move || {
                if expected == revision.get() && source.is_mapped() { commit(key); }
            }));
        }
    }));
    gesture.connect_cancel(move |_, _| clear());
    source.connect_unmap(glib::clone!(@weak gesture => move |_| gesture.reset()));
    // GTK 3 disconnects the controller's handlers from the button when the
    // last reference goes away. Do this *during* destroy, while the button's
    // other handlers still exist, rather than when GTK frees this callback.
    let owner = Cell::new(Some(gesture));
    source.connect_destroy(move |_| drop(owner.take()));
}

#[cfg(test)]
mod tests {
    #[test]
    fn stable_drop_and_invalid_targets() {
        let mut keys = vec![1, 2, 3, 4];
        assert!(super::relocate(&mut keys, &1, &3));
        assert_eq!(keys, [2, 3, 1, 4]);
        assert!(super::relocate(&mut keys, &4, &2));
        assert!(!super::relocate(&mut keys, &9, &3));
        assert!(!super::relocate(&mut keys, &1, &1));
        assert_eq!(keys, [4, 2, 3, 1]);
    }
}
