//! Native GTK controls and the miniatures refer to the same targets.
//! Even fully overlapped windows remain available in the list.
use super::*;

pub(super) struct Card {
    pub root: gtk::Box,
    pub id: Project,
    pub map: gtk::Overlay,
    pub head: gtk::Button,
    pub rows: Vec<Row>,
}

pub(super) struct Row {
    pub target: Target,
    pub open: gtk::Button,
    pub move_to: Option<gtk::Button>,
}

pub(super) fn key(project: Project) -> String {
    project.map_or_else(|| "shared".to_string(), |id| id.to_string())
}

impl Card {
    pub fn build(view: &Rc<View>, desk: &Desk) -> Self {
        let id = desk.id;
        let root = ui::vbox(5);
        root.set_widget_name(&format!("canvas-card-{}", key(id)));
        root.style_context().add_class("canvas-card");
        if desk.current {
            root.style_context().add_class("current");
        }
        let moving = view.moving.get();
        let source = matches!(moving, Some(Target::Window(_, project)) if project == id);
        if moving.is_some() && !source {
            root.style_context().add_class("destination");
        }
        let head = gtk::Button::new();
        head.style_context().add_class("canvas-head");
        head.set_widget_name(&format!("canvas-desk-{}", key(id)));
        head.set_height_request(44);
        let line = ui::hbox(7);
        let (icon, action) = match (moving, id) {
            (Some(_), _) if source => ("edit-undo-symbolic", "Cancel move"),
            (Some(_), _) => ("go-jump-symbolic", "Move to"),
            (_, None) => ("view-grid-symbolic", "Shared windows"),
            (_, Some(_)) if desk.current => ("object-select-symbolic", "Current workspace"),
            (_, Some(0)) => ("user-home-symbolic", "Switch workspace"),
            _ => ("folder-symbolic", "Switch workspace"),
        };
        line.add(&ui::icon(icon, 18));
        let name = ui::short(&desk.label, "canvas-name", 30);
        line.pack_start(&name, true, true, 0);
        let count = desk.items.len();
        let badge = ui::label(&count.to_string(), "canvas-count");
        badge.set_xalign(0.5);
        badge.set_valign(gtk::Align::Center);
        line.add(&badge);
        head.add(&line);
        let description = format!(
            "{} · {} · {} {count}",
            tr(action),
            desk.label,
            tr("Windows")
        );
        head.set_tooltip_text(Some(&description));
        ui::accessible_name(&head, &description);
        head.connect_clicked(
            glib::clone!(@weak view =>move |button|if button.is_mapped(){view.choose(id);}),
        );
        let map = map::build(view, desk, &description);
        root.add(&head);
        root.pack_start(&map, true, true, 0);

        let mut rows = Vec::new();
        if moving.is_some() || count == 0 {
            let hint = if source {
                "Cancel move"
            } else if moving.is_some() && id.is_none() {
                "Show on all workspaces"
            } else if moving.is_some() {
                "Move here"
            } else if id.is_none() {
                "Windows visible on every project"
            } else {
                "No windows here"
            };
            let label = ui::short(tr(hint), "canvas-empty", 28);
            label.set_xalign(0.5);
            if moving.is_some() {
                // The visible call to action works wherever it is tapped.
                // The heading provides the single keyboard stop on a card.
                let action = gtk::Button::new();
                action.set_can_focus(false);
                action.set_height_request(44);
                action.add(&label);
                ui::accessible_name(&action, &description);
                if let Some(a) = action.accessible() {
                    a.set_role(gtk::atk::Role::RedundantObject);
                }
                action.connect_clicked(
                    glib::clone!(@weak view=>move |button| if button.is_mapped(){view.choose(id);}),
                );
                root.add(&action);
            } else {
                label.set_height_request(44);
                root.add(&label);
            }
        } else {
            let list = ui::vbox(3);
            for (i, item) in desk.items.iter().enumerate() {
                let line = ui::hbox(4);
                let row = Row::build(view, item, i, &line);
                rows.push(row);
                list.add(&line);
            }
            let limit = view.shape.get().list_rows;
            if count > limit as usize {
                let scroll = ui::scroll(&list);
                view.bind_wheel(&scroll);
                scroll.set_min_content_height(limit * 48);
                ui::accessible_name(&scroll, &format!("{} · {}", tr("Windows"), desk.label));
                root.add(&scroll);
            } else {
                root.add(&list);
            }
        }
        Self {
            root,
            id,
            map,
            head,
            rows,
        }
    }
}

impl Row {
    fn build(view: &Rc<View>, item: &Item, index: usize, line: &gtk::Box) -> Self {
        let target = item.target;
        let open = gtk::Button::new();
        open.set_height_request(44);
        let name = match target {
            Target::Window(id, _) => format!("canvas-window-{id}"),
            Target::Tool(_) => format!("canvas-tool-{index}"),
        };
        open.set_widget_name(&name);
        open.style_context().add_class("canvas-row");
        let content = ui::hbox(7);
        content.add(&item.image(22));
        content.pack_start(&ui::short(&item.title, "canvas-caption", 32), true, true, 0);
        if item.minimized {
            content.add(&ui::icon("window-minimize-symbolic", 16));
        } else if item.active {
            content.add(&ui::icon("object-select-symbolic", 16));
        }
        open.add(&content);
        let description = item.description();
        open.set_tooltip_text(Some(&description));
        ui::accessible_name(&open, &format!("{} · {description}", index + 1));
        open.connect_clicked(
            glib::clone!(@weak view =>move|button|if button.is_mapped(){view.open(target);}),
        );
        line.pack_start(&open, true, true, 0);
        let move_to = if let (true, Target::Window(id, _)) = (item.movable, target) {
            view.bind_drag(&open, target);
            let button = icon_button(
                &format!("canvas-move-{id}"),
                "go-jump-symbolic",
                "Move window · Ctrl+M",
            );
            let label = format!("{} · {description}", tr("Move window · Ctrl+M"));
            ui::accessible_name(&button, &label);
            button.set_tooltip_text(Some(&label));
            button.connect_clicked(
                glib::clone!(@weak view=> move|b| if b.is_mapped(){view.begin_move(target);}),
            );
            line.add(&button);
            Some(button)
        } else {
            None
        };
        Self {
            target,
            open,
            move_to,
        }
    }
}
