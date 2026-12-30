//! Synthetic hardware. Exercise the login editor and guard without opening
//! an output configuration connection or touching a desktop profile.
use super::*;
use crate::displays::{guard, wire::Commit, Update};
use AdaptiveSync::*;

pub(super) fn two_monitors() -> Layout {
    let mut layout = sample(2);
    layout.outputs[0].current.sync = Some(Off);
    layout.outputs[0].sync_support = SyncSupport::Supported;
    layout.outputs[1].current.sync = Some(On);
    layout.outputs[1].sync_support = SyncSupport::RequiresModeset;
    layout
}

#[test]
fn only_reversible_policies_are_editable_on_each_display() {
    let mut layout = two_monitors();
    assert_eq!(layout.outputs[0].sync_options(), &[Off, Automatic, On]);
    assert_eq!(layout.outputs[1].sync_options(), &[Off, On]);
    let mut values = layout.choices();
    values[0].sync = Some(Automatic);
    values[1].sync = Some(Off);
    assert!(layout.validate(Scope::Login, &values).is_ok());
    values[1].sync = Some(Automatic);
    assert!(layout.validate(Scope::Login, &values).is_err());
    values[1].sync = None;
    assert!(layout.validate(Scope::Login, &values).is_err());
    for (support, policy) in [
        (SyncSupport::Unknown, Some(Off)),
        (SyncSupport::Unsupported, Some(Off)),
        (SyncSupport::Supported, None),
        (SyncSupport::RequiresModeset, Some(Automatic)),
    ] {
        layout.outputs[0].sync_support = support;
        layout.outputs[0].current.sync = policy;
        assert!(layout.outputs[0].sync_options().is_empty());
        let mut next = layout.choices();
        next[0].mode = layout.outputs[0].modes[1];
        assert!(layout.validate(Scope::Login, &next).is_ok());
        next[0].sync = Some(On);
        assert!(layout.validate(Scope::Login, &next).is_err());
    }
    let mut virtual_window = two_monitors();
    virtual_window.outputs.truncate(1);
    virtual_window.outputs[0].name = "WINIT-0".into();
    assert!(virtual_window
        .validate(Scope::Virtual, &values[..1])
        .is_err());
}

#[test]
fn confirm_and_restore_policy_without_clobbering_other_changes() {
    let mut old = two_monitors();
    old.outputs[0].current.sync = Some(Automatic);
    let mut trial = old.clone();
    trial.serial += 1;
    trial.outputs[0].current.sync = Some(On);
    trial.outputs[0].current.mode = old.outputs[0].modes[1];
    let values = trial.choices();
    let confirm = |actual: &Layout| {
        guard::confirmation(&old, &values, Ok(Commit::Confirmed(actual.clone()))).unwrap()
    };
    assert!(old.validate(Scope::Login, &values).is_ok());
    assert_eq!(confirm(&trial).as_ref(), Some(&trial));
    let mut repeated = trial.clone();
    repeated.serial += 1;
    assert_eq!(confirm(&repeated).as_ref(), Some(&repeated));
    assert_eq!(
        repeated.rollback(Scope::Login, &old, &trial),
        Some(old.choices())
    );
    // A modeset cannot silently turn an available Automatic into forced On.
    let mut changed = trial.clone();
    changed.outputs[0].sync_support = SyncSupport::RequiresModeset;
    assert!(confirm(&changed).is_none());
    let previous = changed.rollback(Scope::Login, &old, &trial).unwrap();
    let first = changed.with_available_sync(&previous);
    assert_eq!(first[0].sync, Some(On));
    assert_eq!(first[0].mode, old.outputs[0].current.mode);
    changed.outputs[0].current = first[0];
    assert_ne!(changed.with_available_sync(&previous), previous);
    changed.outputs[0].sync_support = SyncSupport::Supported;
    assert_eq!(changed.with_available_sync(&previous), previous);
    for policy in [None, Some(Off), Some(Automatic)] {
        let mut actual = trial.clone();
        actual.outputs[0].current.sync = policy;
        assert!(confirm(&actual).is_none());
        // Restore the rate if the policy stayed at its initial value.
        // A different policy might be a later edit from another client.
        assert_eq!(
            actual.rollback(Scope::Login, &old, &trial),
            (policy == Some(Automatic)).then(|| old.choices())
        );
    }
    let mut external = trial.clone();
    external.outputs[1].current.sync = Some(Off);
    let restored = external.rollback(Scope::Login, &old, &trial).unwrap();
    assert_eq!(restored[0], old.outputs[0].current);
    assert_eq!(restored[1], external.outputs[1].current);
    external.outputs[0].id += 10;
    assert!(external.rollback(Scope::Login, &old, &trial).is_none());
}

#[test]
fn rate_preview_rolls_back_if_the_driver_forces_adaptive_sync_off() {
    for (policy, capability) in [
        (Automatic, SyncSupport::Unsupported),
        (Automatic, SyncSupport::RequiresModeset),
        (On, SyncSupport::Unsupported),
    ] {
        let mut old = two_monitors();
        old.outputs[0].modes[0].mhz = 144_000;
        old.outputs[0].modes[1].mhz = 240_000;
        old.outputs[0].current.mode = old.outputs[0].modes[0];
        old.outputs[0].current.sync = Some(policy);
        let mut trial = old.clone();
        trial.outputs[0].current.mode = old.outputs[0].modes[1];
        assert!(old.validate(Scope::Login, &trial.choices()).is_ok());

        let mut actual = trial.clone();
        actual.serial += 1;
        actual.outputs[0].current.sync = Some(Off);
        actual.outputs[0].sync_support = capability;
        assert!(guard::confirmation(
            &old,
            &trial.choices(),
            Ok(Commit::Confirmed(actual.clone())),
        )
        .unwrap()
        .is_none());
        let previous = actual.rollback(Scope::Login, &old, &trial).unwrap();
        assert_eq!(previous, old.choices());
        let first = actual.with_available_sync(&previous);
        assert_eq!(first[0].mode.mhz, 144_000);
        assert_eq!(first[0].sync, Some(Off));
        assert!(actual.validate(Scope::Login, &first).is_ok());
        let mut restored = actual.clone();
        restored.outputs[0].current = first[0];
        assert_eq!(restored.with_available_sync(&previous), first);
        restored.outputs[0].sync_support = SyncSupport::Supported;
        assert_eq!(restored.with_available_sync(&previous), previous);

        // Do not infer a forced change from a missing report, an Off
        // choice on capable hardware, or a concurrent layout edit.
        for support in [SyncSupport::Unknown, SyncSupport::Supported] {
            let mut changed = actual.clone();
            changed.outputs[0].sync_support = support;
            assert!(changed.rollback(Scope::Login, &old, &trial).is_none());
        }
        let mut changed = actual.clone();
        changed.outputs[0].current.scale += 250;
        assert!(changed.rollback(Scope::Login, &old, &trial).is_none());
        let mut replacement = actual.clone();
        replacement.outputs[0].id += 10;
        assert!(replacement.rollback(Scope::Login, &old, &trial).is_none());
        trial.outputs[0].current.sync = Some(if policy == On { Automatic } else { On });
        assert!(actual.rollback(Scope::Login, &old, &trial).is_none());
    }
}

#[test]
fn rollback_recovers_when_policy_changed_but_refresh_rate_did_not() {
    let mut old = two_monitors();
    old.outputs[0].current.sync = Some(Automatic);
    let mut trial = old.clone();
    trial.outputs[0].current.sync = Some(On);
    trial.outputs[0].current.mode = old.outputs[0].modes[1];
    let mut actual = old.clone();
    actual.serial += 1;
    actual.outputs[0].current.sync = Some(On);
    assert!(guard::confirmation(
        &old,
        &trial.choices(),
        Ok(Commit::Confirmed(actual.clone())),
    )
    .unwrap()
    .is_none());
    assert_eq!(
        actual.rollback(Scope::Login, &old, &trial),
        Some(old.choices())
    );

    // A third policy, an external scale edit or a replacement connector
    // is outside the scope of the original transaction.
    actual.outputs[0].current.sync = Some(Off);
    assert!(actual.rollback(Scope::Login, &old, &trial).is_none());
    actual.outputs[0].current.sync = Some(On);
    actual.outputs[0].current.scale += 250;
    assert!(actual.rollback(Scope::Login, &old, &trial).is_none());
    actual.outputs[0].current.scale = old.outputs[0].current.scale;
    actual.outputs[0].id += 10;
    assert!(actual.rollback(Scope::Login, &old, &trial).is_none());
}

#[test]
fn a_disabled_connector_has_no_policy_until_it_is_enabled() {
    let mut old = two_monitors();
    let mut values = old.choices();
    values[1].sync = Some(Off);
    old.toggle(&mut values, 1, false);
    assert_eq!(values[1].sync, Some(On));
    assert!(old.validate(Scope::Login, &values).is_ok());
    values[1].sync = Some(Off);
    assert!(old.validate(Scope::Login, &values).is_err());
    old.outputs[1].current.on = false;
    old.outputs[1].current.sync = None;
    old.outputs[1].sync_support = SyncSupport::Unknown;
    let mut values = old.choices();
    old.toggle(&mut values, 1, true);
    assert!(old.validate(Scope::Login, &values).is_ok());
    let mut trial = two_monitors();
    trial.serial += 1;
    let confirmed = guard::confirmation(&old, &values, Ok(Commit::Confirmed(trial.clone())))
        .unwrap()
        .unwrap();
    assert_eq!(confirmed.outputs[1].current.sync, Some(On));
    assert_eq!(
        trial.rollback(Scope::Login, &old, &confirmed),
        Some(old.choices())
    );
    trial.outputs[1].current.sync = Some(Off);
    assert!(trial.rollback(Scope::Login, &old, &confirmed).is_none());
    values[1].sync = Some(On);
    assert!(old.validate(Scope::Login, &values).is_err());
}

#[test]
#[ignore = "scripts/test-wayland [--nested] display_controls_adaptive_sync"]
fn display_controls_adaptive_sync() {
    use gtk::prelude::*;
    use std::{env, time::Duration};
    assert_eq!(env::var("HOME").as_deref(), Ok("/case/fixture/home"));
    env::set_var("XDG_CONFIG_HOME", "/case/fixture/display-adaptive-sync");
    let large = env::var("ASTER_TEST_COMPOSITOR").as_deref() == Ok("cosmic");
    gtk::init().unwrap();
    if large {
        crate::config::save(
            "accessibility",
            &serde_json::json!({"size":"larger","contrast":true}),
        )
        .unwrap();
        crate::config::save("language", &serde_json::json!({"language":"spanish"})).unwrap();
    }
    crate::locale::initialize();
    crate::install_styles();
    let (frame, page) = crate::displays::view(true, Some(Scope::Login));
    let parent = gtk::Window::new(gtk::WindowType::Toplevel);
    parent.set_default_size(700, 480);
    parent.add(&frame);
    parent.show_all();
    fn pump() {
        let wait = glib::MainLoop::new(None, false);
        let done = wait.clone();
        glib::timeout_add_local_once(Duration::from_millis(130), move || done.quit());
        wait.run();
    }
    fn find(w: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
        if w.widget_name().as_str() == name {
            return Some(w.clone());
        }
        w.downcast_ref::<gtk::Container>()?
            .children()
            .into_iter()
            .find_map(|c| find(&c, name))
    }
    let widget = |id| find(frame.upcast_ref(), id).unwrap();
    let combo = |id| widget(id).downcast::<gtk::ComboBoxText>().unwrap();
    let mut layout = two_monitors();
    let show = |layout: &Layout| {
        page.updated(Update {
            layout: layout.clone(),
            confirm_by_us: None,
            message: "Displays changed. Check the current arrangement before applying.".into(),
        });
        pump();
    };
    show(&layout);
    let scroll = widget("display-content")
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let hor = scroll.hadjustment();
    assert!(hor.upper() <= hor.page_size() + 1.);
    let field = "display-adaptive-sync";
    let picker = combo(field);
    let info = picker.accessible().unwrap();
    assert!(info.name().unwrap().contains("VRR"));
    assert!(info.description().is_some_and(|d| !d.is_empty()));
    assert_eq!(picker.active(), Some(0));
    assert!(picker.allocated_height() >= 44);
    picker.grab_focus();
    picker.set_active(Some(1));
    pump();
    assert_eq!(page.focused_field().as_deref(), Some(field));
    assert_eq!(
        combo(field).active_text().as_deref(),
        Some(Automatic.label())
    );
    assert!(widget("display-apply").is_sensitive());
    let summary = widget("display-changes").downcast::<gtk::Label>().unwrap();
    assert!(summary.text().contains(if large {
        "Desactivada → Automática"
    } else {
        "Off → Automatic"
    }));
    layout.serial += 1;
    show(&layout);
    assert_eq!(combo(field).active(), Some(1));
    assert_eq!(
        page.draft.borrow().as_ref().unwrap().layout.serial,
        layout.serial
    );
    let vertical = scroll.vadjustment();
    vertical.set_value(vertical.upper() - vertical.page_size());
    pump();
    crate::ui::capture_widget(&parent, "display-adaptive-sync");
    combo(field).set_active(Some(2));
    pump();
    let warning = || {
        let help = widget("display-adaptive-sync-info")
            .downcast::<gtk::Label>()
            .unwrap();
        assert!(help.text().contains("Esc"));
        assert!(help.text().contains(Off.label()));
        assert_eq!(
            combo(field).accessible().unwrap().description().as_deref(),
            Some(help.text().as_str())
        );
        assert!(hor.upper() <= hor.page_size() + 1.);
        help.text()
    };
    assert!(warning().contains(Automatic.label()));
    crate::ui::capture_widget(&parent, "display-vrr-desktop");
    combo(field).set_active(Some(1));
    pump();
    combo("display-select").set_active(Some(1));
    pump();
    assert_eq!(combo(field).model().unwrap().iter_n_children(None), 2);
    assert_eq!(combo(field).active_text().as_deref(), Some(On.label()));
    assert!(!warning().contains(Automatic.label()));
    assert_eq!(
        page.draft.borrow().as_ref().unwrap().confirmation_head(),
        Some(1)
    );
    widget("display-reset")
        .downcast::<gtk::Button>()
        .unwrap()
        .clicked();
    pump();
    assert!(!widget("display-apply").is_sensitive());
    layout.outputs[1].sync_support = SyncSupport::Unsupported;
    layout.serial += 1;
    show(&layout);
    assert!(find(frame.upcast_ref(), field).is_none());
    assert!(widget("display-adaptive-sync-info").is_sensitive());
    assert!(widget("display-refresh-rate").is_sensitive());
    page.disconnect();
    parent.close();
}
