//! Physical pointer events on the disposable Wayland test seat.
use super::*;

pub(super) fn send(action: u8) {
    let pipe = std::env::var("ASTER_TEST_PULSE").unwrap();
    assert_eq!(pipe, "/case/fixture/runtime/shift");
    fs::write(pipe, [action]).unwrap();
}
pub(in crate::lumen) fn event(action: u8) {
    send(action);
    pump(90);
}
pub(super) fn move_to(x: i32, y: i32) {
    assert!((0..1600).contains(&x) && (0..1000).contains(&y));
    fs::write(
        "/case/fixture/runtime/aster-window-point",
        format!("{x} {y}"),
    )
    .unwrap();
    send(b':');
}

pub(in crate::lumen) fn point_at(x: i32, y: i32) {
    move_to(x, y);
    pump(90);
}
