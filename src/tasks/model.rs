//! Combine saved pins with windows reported by the compositor. A launch
//! request alone cannot tell the panel whether an app is running.
//!
//! The first matching window occupies the app's pin even when grouping is
//! off. Anonymous windows stay separate because an empty app ID provides
//! no evidence that two windows belong to the same application.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub id: u32,
    pub app_id: String,
    pub title: String,
    pub active: bool,
    pub minimized: bool,
}

impl From<crate::windows::Task> for Window {
    fn from(task: crate::windows::Task) -> Self {
        Self {
            id: task.id,
            app_id: task.app_id,
            title: task.title,
            active: task.active && !task.minimized && !task.project_hidden,
            // Only a user minimize should be labeled as such in Overview.
            minimized: task.minimized && !task.project_hidden,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Item {
    pub desktop_id: Option<String>,
    pub pinned_slot: bool,
    pub windows: Vec<Window>,
    pub preview: Option<super::preview::Status>,
}

pub(super) fn arrange<'a>(
    pins: Vec<String>,
    windows: impl IntoIterator<Item = &'a Window>,
    group: bool,
    lookup: impl Fn(&str) -> Option<String>,
) -> Vec<Item> {
    let mut items: Vec<_> = pins
        .into_iter()
        .map(|id| Item {
            desktop_id: Some(id),
            pinned_slot: true,
            windows: Vec::new(),
            preview: None,
        })
        .collect();
    for window in windows {
        let desktop_id = lookup(&window.app_id);
        // Without grouping the first matching window still occupies its pin.
        // Unknown but nonempty app IDs may group together. Two anonymous
        // surfaces have no evidence of common ownership, so leave them apart.
        let slot = items.iter_mut().find(|item| {
            if !group && !item.windows.is_empty() {
                return false;
            }
            if let Some(id) = &desktop_id {
                return item.desktop_id.as_ref() == Some(id);
            }
            item.desktop_id.is_none()
                && !window.app_id.is_empty()
                && item
                    .windows
                    .first()
                    .is_some_and(|w| w.app_id == window.app_id)
        });
        if let Some(item) = slot {
            item.windows.push(window.clone());
        } else {
            items.push(Item {
                desktop_id,
                pinned_slot: false,
                windows: vec![window.clone()],
                preview: None,
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(id: &str) -> Option<String> {
        matches!(id, "editor" | "test-edit").then(|| "org.test.Editor.desktop".into())
    }

    fn window(id: u32, app_id: &str) -> Window {
        Window {
            id,
            app_id: app_id.to_owned(),
            title: "unrelated document".into(),
            active: false,
            minimized: false,
        }
    }

    #[test]
    fn first_window_takes_its_pin_and_grouping_is_optional() {
        let pins = vec![
            "org.test.Files.desktop".into(),
            "org.test.Editor.desktop".into(),
        ];
        let live = [
            window(2, "editor"),
            window(4, "test-edit"),
            window(5, "other"),
        ];
        let together = arrange(pins.clone(), &live, true, lookup);
        assert_eq!(together.len(), 3);
        assert!(together[0].pinned_slot && together[0].windows.is_empty());
        assert_eq!(together[1].windows.len(), 2);
        assert_eq!(together[1].windows[1].id, 4);
        let apart = arrange(pins, &live, false, lookup);
        assert_eq!(apart.len(), 4);
        assert!(apart[1].pinned_slot && !apart[2].pinned_slot);
        assert_eq!(apart[2].windows[0].id, 4);
    }

    #[test]
    fn unregistered_app_windows_still_work_and_anonymous_ones_do_not_merge() {
        let live = [
            window(1, "demo"),
            window(2, "demo"),
            window(3, ""),
            window(4, ""),
        ];
        let items = arrange(vec![], &live, true, lookup);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].windows.len(), 2);
        assert!(items.iter().all(|item| item.desktop_id.is_none()));
    }
}
