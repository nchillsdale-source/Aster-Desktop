//! File transfer policy lives in Aster Settings. Lumen observes the same
//! private file, so changes also reach transfers in other open windows.
use super::history;
use crate::{config, locale::tr, lumen::thumbnail_settings, ui};
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, path::Path, rc::Rc};

pub(super) const KEY: &str = "lumen-transfers";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub(super) struct Preferences {
    pub concurrency: u8,
    pub limit_mib: u32,
    pub verify: bool,
    pub history: bool,
    pub notify: bool,
    pub recovery: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            concurrency: 2,
            limit_mib: 0,
            verify: false,
            history: true,
            notify: true,
            recovery: true,
        }
    }
}

impl Preferences {
    pub(super) fn bounded(mut self) -> Self {
        self.concurrency = self.concurrency.clamp(1, 4);
        self.limit_mib = self.limit_mib.min(10240);
        self
    }

    pub fn load() -> Self {
        config::private_profile::<Self>(0, KEY, 4096)
            .map(Self::bounded)
            .unwrap_or_else(|_| Self {
                history: false,
                recovery: false,
                notify: false,
                ..Self::default()
            })
    }
}

type Update = Rc<dyn Fn(Preferences)>;

struct Form {
    group: gtk::Box,
    error: gtk::Label,
    syncing: Rc<Cell<bool>>,
    update: Vec<Update>,
}
impl Form {
    fn number(
        &mut self,
        id: &str,
        title: &str,
        help: &str,
        bounds: (f64, f64),
        read: fn(Preferences) -> u32,
        write: fn(&mut Preferences, u32),
    ) {
        let caption = ui::paragraph(tr(title), "transfer-caption");
        let spin = gtk::SpinButton::with_range(bounds.0, bounds.1, 1.);
        spin.set_numeric(true);
        spin.set_widget_name(&format!("settings-transfers-{id}"));
        spin.set_height_request(44);
        spin.set_width_chars(6);
        spin.set_halign(gtk::Align::Start);
        ui::preferences::scroll_page_first(&spin);
        caption.set_mnemonic_widget(Some(&spin));
        if let Some(info) = spin.accessible() {
            info.set_name(tr(title));
            info.set_description(tr(help));
        }
        self.group.add(&caption);
        self.group.add(&spin);
        self.group.add(&ui::paragraph(tr(help), "pref-help"));
        self.update
            .push(Rc::new(glib::clone!(@weak spin=>move |prefs:Preferences| {
                let value=f64::from(read(prefs));
                if spin.value()!=value {spin.set_value(value);}
            })));
        spin.connect_value_changed(
            glib::clone!(@weak self.error as error,@strong self.syncing as syncing=> move|control|{
                if syncing.get() || !control.is_mapped(){return}
                if !save(&error,|prefs|write(prefs,control.value_as_int() as u32)){
                    syncing.set(true);
                    control.set_value(f64::from(read(Preferences::load())));
                    syncing.set(false);
                }
            }),
        );
    }

    fn toggle(
        &mut self,
        id: &str,
        title: &str,
        help: &str,
        value: fn(&mut Preferences) -> &mut bool,
    ) {
        let toggle = gtk::CheckButton::with_label(tr(title));
        toggle.set_widget_name(&format!("settings-transfers-{id}"));
        toggle.style_context().add_class("pref-check");
        toggle.set_height_request(44);
        if let Some(label) = toggle.child().and_downcast::<gtk::Label>() {
            label.set_line_wrap(true);
            label.set_line_wrap_mode(pango::WrapMode::WordChar);
        }
        if let Some(info) = toggle.accessible() {
            info.set_name(tr(title));
            info.set_description(tr(help));
        }
        self.group.add(&toggle);
        let hint = ui::paragraph(tr(help), "pref-help");
        hint.set_margin_start(24);
        self.group.add(&hint);
        self.update.push(Rc::new(
            glib::clone!(@weak toggle=>move |mut prefs:Preferences| {
                toggle.set_active(*value(&mut prefs));
            }),
        ));
        toggle.connect_toggled(
            glib::clone!(@weak self.error as error,@strong self.syncing as syncing=>move|control|{
                if syncing.get() || !control.is_mapped() {return}
                if !save(&error,|prefs|*value(prefs)=control.is_active()){
                    syncing.set(true);
                    control.set_active(*value(&mut Preferences::load()));
                    syncing.set(false);
                }
            }),
        );
    }
}

fn save(error: &gtk::Label, change: impl FnOnce(&mut Preferences)) -> bool {
    if history::edit(change).is_err() {
        error.set_text(tr("Could not save transfer settings."));
        error.show();
        return false;
    }
    error.hide();
    true
}

pub(crate) fn panel() -> gtk::Widget {
    let page = ui::vbox(12);
    let group = ui::preferences::group(tr("File Transfers"));
    let error = ui::paragraph("", "warning");
    error.set_no_show_all(true);
    if let Some(info) = error.accessible() {
        info.set_role(gtk::atk::Role::Alert);
    }
    let open = ui::button(tr("Open Transfer Manager"), "secondary");
    open.set_widget_name("settings-transfers-open");
    open.set_height_request(44);
    super::wrap_button(&open);
    open.connect_clicked(glib::clone!(@weak error=>move |_|{
        if crate::launch_view("--lumen-tool",Path::new("transfers")).is_err(){
            error.set_text(tr("Could not open Lumen."));
            error.show();
        }else{error.hide();}
    }));
    group.add(&open);
    group.add(&ui::paragraph(
        tr("Press Ctrl+J in Lumen to manage copies, moves and browser downloads."),
        "pref-help",
    ));
    let syncing = Rc::new(Cell::new(false));
    let mut form = Form {
        group: group.clone(),
        error: error.clone(),
        syncing: syncing.clone(),
        update: Vec::new(),
    };
    form.number(
        "concurrency",
        "Simultaneous transfers",
        "Run 1 to 4 file transfers at a time across Lumen windows.",
        (1., 4.),
        |p| p.concurrency.into(),
        |p, n| p.concurrency = n as u8,
    );
    form.number(
        "limit",
        "Speed limit in MiB/s",
        "Share one speed limit across file copies. Set to 0 for unlimited speed.",
        (0., 10240.),
        |p| p.limit_mib,
        |p, n| p.limit_mib = n,
    );
    form.toggle(
        "verify",
        "Verify new copies",
        "Read both files again and compare every byte before publishing a copy.",
        |p| &mut p.verify,
    );
    form.toggle("recovery","Allow interrupted copies to resume","For new individual files of 1 MiB or more, keep a private record of both paths until the copy finishes. Review interruptions in Transfer Manager.",|p|&mut p.recovery);
    form.toggle(
        "notify",
        "Notify when transfers finish",
        "Send completion and error notifications without filenames.",
        |p| &mut p.notify,
    );
    form.toggle("history","Keep file transfer history","Keep the last 50 results on this device, including filenames. Turning this off clears file history.",|p|&mut p.history);
    group.add(&error);
    page.add(&group);
    page.add(&crate::downloads::settings());
    ui::preferences::on_search(
        &page,
        glib::clone!(@weak page=>move|query| {
            if let Some(index) = crate::downloads::browser_index(query) {
                if let Some(combo) = find(page.upcast_ref(),"settings-downloads-browser").and_downcast::<gtk::ComboBoxText>() {
                    combo.set_active(Some(index));
                }
            }
            let id=search_target(query);
            let control=find(page.upcast_ref(),&id).filter(|widget|widget.is_sensitive()&&widget.is_mapped());
            let fallback=||if id=="settings-downloads-connect"{
                find(page.upcast_ref(),"settings-downloads-copy-address")
                    .filter(|widget|widget.is_sensitive()&&widget.is_mapped())
                    .or_else(||find(page.upcast_ref(),"settings-downloads-enable"))
            }else{None};
            if let Some(control)=control.or_else(fallback){
                // Search can focus a newly mapped consent row before its
                // explanation has wrapped to the available page width.
                if let Some(button)=control.downcast_ref::<gtk::Button>()
                    .filter(|_|id.starts_with("settings-downloads-")){
                    crate::downloads::focus_step(button);
                }else{control.grab_focus();}
            }
        }),
    );
    let update = form.update;
    let reflect = move || {
        let prefs = Preferences::load();
        syncing.set(true);
        for set in &update {
            set(prefs);
        }
        syncing.set(false);
    };
    reflect();
    let watcher = Rc::new(Cell::new(None));
    page.connect_map(glib::clone!(@strong watcher=>move |_|{
        watcher.set(thumbnail_settings::observe(KEY,reflect.clone()));
        reflect();
    }));
    page.connect_unmap(move |_| {
        if let Some(monitor) = watcher.take() {
            monitor.cancel();
        }
    });
    page.upcast()
}

fn find(root: &gtk::Widget, id: &str) -> Option<gtk::Widget> {
    if root.widget_name() == id {
        return Some(root.clone());
    }
    root.downcast_ref::<gtk::Container>()?
        .children()
        .into_iter()
        .find_map(|child| find(&child, id))
}

fn search_target(query: &str) -> String {
    let query = query.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| query.contains(word));
    let name = if has(&[
        "extension",
        "extensi",
        "connect",
        "conexión",
        "conectar",
        "pair",
        "bridge",
        "enlazar",
    ]) {
        return "settings-downloads-connect".to_owned();
    } else if has(&[
        "browser",
        "download",
        "firefox",
        "brave",
        "chrom",
        "descarga",
        "navegador",
    ]) {
        return "settings-downloads-enable".to_owned();
    } else if has(&[
        "speed",
        "limit",
        "bandwidth",
        "velocidad",
        "límite",
        "ancho de banda",
        "mib",
    ]) {
        "limit"
    } else if has(&[
        "verify",
        "verification",
        "checksum",
        "compare",
        "verifica",
        "compara",
    ]) {
        "verify"
    } else if has(&["history", "clear", "historial", "borrar"]) {
        "history"
    } else if has(&["notif", "alert", "aviso"]) {
        "notify"
    } else if has(&[
        "interrupt",
        "resume",
        "recover",
        "reanudar",
        "recuper",
        "interrump",
    ]) {
        "recovery"
    } else if has(&["parallel", "queue", "concurr", "simult", "cola", "paralel"]) {
        "concurrency"
    } else {
        "open"
    };
    format!("settings-transfers-{name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_use_safe_defaults_and_bound_parallelism() {
        let p: Preferences =
            serde_json::from_str(r#"{"concurrency":255,"limit_mib":12345}"#).unwrap();
        assert_eq!(
            p.bounded(),
            Preferences {
                concurrency: 4,
                limit_mib: 10240,
                ..Default::default()
            }
        );
        assert_eq!(
            Preferences {
                concurrency: 0,
                ..Default::default()
            }
            .bounded()
            .concurrency,
            1
        );
    }
    #[test]
    fn search_focuses_transfer_controls_and_browser_links() {
        for (needle, widget) in [
            ("Límite de velocidad", "transfers-limit"),
            ("parallel transfers", "transfers-concurrency"),
            ("Transfer notifications", "transfers-notify"),
            ("Verify copies", "transfers-verify"),
            ("resume interrupted", "transfers-recovery"),
            ("Historial de archivos", "transfers-history"),
            ("Firefox downloads", "downloads-enable"),
            ("Brave Origin", "downloads-enable"),
            ("Extensión", "downloads-connect"),
            ("Transfer Manager", "transfers-open"),
        ] {
            assert_eq!(search_target(needle), format!("settings-{widget}"));
        }
    }
}
