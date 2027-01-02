//! Choose the output once, before the newly activated client can move the
//! visual across displays. Reuse only Aster's wallpaper artwork as a backdrop.
use super::*;
use crate::nested;

pub(super) struct Output {
    pub monitor: gdk::Monitor,
    pub on_panel: bool,
    pub width: i32,
    pub height: i32,
    connector: Option<String>,
}

fn intersection(rect: (i32, i32, i32, i32), width: i32, height: i32) -> i64 {
    let (x, y, w, h) = rect;
    let pixels = |origin: i32, size: i32, limit: i32| {
        let edge = origin.saturating_add(size.max(0)).clamp(0, limit.max(0));
        i64::from(edge - origin.clamp(0, limit.max(0)))
    };
    pixels(x, w, width) * pixels(y, h, height)
}

impl Output {
    pub fn current(shell: &Shell, active: Option<u32>) -> Option<Self> {
        let display = shell.window.display();
        let panel = nested::panel_monitor()
            .or_else(|| {
                shell
                    .window
                    .window()
                    .and_then(|w| display.monitor_at_window(&w))
            })
            .or_else(|| display.primary_monitor())
            .or_else(|| display.monitor(0))?;
        let windows = shell.taskbar().windows();
        let placements = active
            .filter(|_| display.n_monitors() > 1)
            .map(|id| windows.switcher_outputs(id))
            .unwrap_or_default();
        let (monitor, connector) = if placements.is_empty() {
            (panel.clone(), nested::current_connector())
        } else {
            // A spanning window reports a different local rectangle on
            // each output. Prefer the largest visible portion, preserving
            // the desktop's panel monitor on ties or absent geometry.
            let (_, _, monitor, connector) = (0..display.n_monitors())
                .filter_map(|index| {
                    let connector = crate::displays::connector(index)?;
                    let (_, rect) = placements
                        .iter()
                        .find(|(port, _)| port.as_ref() == connector)?;
                    let monitor = display.monitor(index)?;
                    let g = monitor.geometry();
                    let area = rect.map_or(0, |r| intersection(r, g.width(), g.height()));
                    Some((area, monitor == panel, monitor, connector))
                })
                .max_by_key(|(area, primary, ..)| (*area, *primary))?;
            (monitor, Some(connector))
        };
        let g = monitor.geometry();
        let (width, height) = (g.width(), g.height());
        // The offline test host supports additional shape checks without
        // changing any display settings. Production always uses the monitor.
        #[cfg(test)]
        let (width, height) = if shell.layers.is_some() {
            (width, height)
        } else {
            (
                shell.window.allocated_width(),
                shell.window.allocated_height(),
            )
        };
        Some(Self {
            on_panel: monitor == panel,
            monitor,
            width,
            height,
            connector,
        })
    }

    pub fn bars(&self, shell: &Shell) -> (i32, i32) {
        let height = if self.on_panel {
            shell.taskbar().height()
        } else {
            0
        };
        if shell.taskbar().top() {
            (height, 0)
        } else {
            (0, height)
        }
    }

    fn canvas(&self, shell: &Shell) -> Option<gtk::Overlay> {
        if self.on_panel {
            return Some(shell.board.canvas.clone());
        }
        let port = self.connector.as_ref()?;
        nested::wallpaper_canvases()
            .into_iter()
            .find(|(id, _)| id.as_ref() == Some(port))
            .map(|(_, canvas)| canvas)
    }

    /// One bounded texture per burst, using ready wallpaper pixels only.
    /// Never draw the desktop overlay, a widget, an app or the compositor.
    /// Pending or unavailable artwork gets a built-in twilight gradient.
    pub fn backdrop(&self, shell: &Shell) -> Option<cairo::ImageSurface> {
        let scale = (1600. / f64::from(self.width))
            .min(1000. / f64::from(self.height))
            .min(1.);
        let w = (f64::from(self.width) * scale).round() as i32;
        let h = (f64::from(self.height) * scale).round() as i32;
        let image = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
        let cr = cairo::Context::new(&image).ok()?;
        let twilight = cairo::LinearGradient::new(0., 0., 0., f64::from(h));
        twilight.add_color_stop_rgb(0., 0.05, 0.11, 0.24);
        twilight.add_color_stop_rgb(0.48, 0.44, 0.42, 0.67);
        twilight.add_color_stop_rgb(1., 0.08, 0.12, 0.24);
        cr.set_source(&twilight).ok()?;
        cr.paint().ok()?;
        if let Some(canvas) = self
            .canvas(shell)
            .filter(|c| !shell.board.wallpaper_pending(c))
        {
            if let Some(player) = shell.board.wallpaper_player(&canvas) {
                player.paint_frame(&cr, w, h).ok()?;
            } else if let Some(still) = canvas
                .child()
                .and_then(|child| child.downcast::<gtk::DrawingArea>().ok())
                .filter(|area| {
                    area.is_mapped() && area.allocated_width() > 1 && area.allocated_height() > 1
                })
            {
                cr.scale(
                    f64::from(w) / f64::from(still.allocated_width()),
                    f64::from(h) / f64::from(still.allocated_height()),
                );
                still.draw(&cr);
            }
        }
        cr.status().ok()?;
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanning_windows_use_logical_output_local_bounds() {
        assert_eq!(intersection((-400, 30, 900, 800), 1920, 1080), 500 * 800);
        assert_eq!(intersection((880, 30, 900, 800), 1280, 720), 400 * 690);
        assert_eq!(intersection((1400, -50, 100, 100), 1280, 720), 0);
        assert_eq!(intersection((40, 30, -1, i32::MAX), 1920, 1080), 0);
        assert_eq!(
            intersection((100, 20, i32::MAX, i32::MAX), 800, 600),
            700 * 580
        );
    }
}
