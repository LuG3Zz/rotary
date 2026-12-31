use crate::action::run_cursor_command;
use crate::config::{CursorPoint, Position};
use crate::{log_debug, log_error, log_info, log_warn};
use anyhow::{anyhow, Result};
use std::path::Path;
use tauri::WebviewWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPlatform {
    /// Linux Wayland with wlr layer-shell (gtk-layer-shell).
    LayerShell,
    /// Linux X11: a normal undecorated window positioned with the GDK pointer.
    X11,
    /// Wayland fallback when layer-shell is unavailable; the compositor places the window.
    WaylandFallback,
    /// Windows / macOS normal window.
    Native,
}

#[derive(Debug, Clone)]
struct MonitorInfo {
    name: Option<String>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    primary: bool,
}

impl MonitorInfo {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Debug, Clone)]
struct Placement {
    monitor_index: usize,
    global_x: f64,
    global_y: f64,
    rel_x: f64,
    rel_y: f64,
    monitor_name: Option<String>,
}

pub fn init_window(window: &WebviewWindow) -> WindowPlatform {
    #[cfg(target_os = "linux")]
    {
        linux::init(window)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        WindowPlatform::Native
    }
}

/// Platform variant to use if the window was somehow shown before `init_window`
/// recorded its real platform (should never happen in normal startup).
pub fn fallback() -> WindowPlatform {
    #[cfg(target_os = "linux")]
    {
        WindowPlatform::WaylandFallback
    }
    #[cfg(not(target_os = "linux"))]
    {
        WindowPlatform::Native
    }
}

/// Diagnostics and a direct GTK show on Linux. Tauri's queued `show()` request
/// is normally sufficient, but calling GTK directly here also makes the layer
/// surface map immediately on the main thread and lets us verify that
/// gtk-layer-shell really attached to the window.
pub fn after_show(window: &WebviewWindow, platform: WindowPlatform) {
    #[cfg(target_os = "linux")]
    {
        if let Err(error) = linux::after_show(window, platform) {
            log_debug!("after_show diagnostics failed: {error:#}");
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, platform);
    }
}

/// Position the window for the next open. On Wayland layer-shell this sets
/// margins; on X11/Windows/macOS it calls the native set_position path.
pub fn place_window(
    window: &WebviewWindow,
    platform: WindowPlatform,
    position: Position,
    window_size: f64,
    cursor_command: Option<&str>,
    config_dir: &Path,
) -> Result<PlacementSummary> {
    #[cfg(target_os = "linux")]
    {
        linux::place(
            window,
            platform,
            position,
            window_size,
            cursor_command,
            config_dir,
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = platform;
        native::place(
            window,
            position,
            window_size,
            cursor_command,
            config_dir,
        )
    }
}

#[derive(Debug, Clone)]
pub struct PlacementSummary {
    pub x: f64,
    pub y: f64,
    pub monitor: Option<String>,
    pub relative: bool,
}

fn cursor_from_command(command: Option<&str>, config_dir: &Path) -> Option<CursorPoint> {
    let command = command?;
    match run_cursor_command(command, config_dir) {
        Ok(point) => {
            log_debug!(
                "cursor_command '{}' -> x={}, y={}, monitor={:?}",
                command,
                point.x,
                point.y,
                point.monitor
            );
            Some(point)
        }
        Err(error) => {
            log_warn!("cursor_command failed, using platform fallback: {error}");
            None
        }
    }
}

fn compute_placement(
    monitors: &[MonitorInfo],
    window_size: f64,
    position: Position,
    cursor: Option<&CursorPoint>,
    monitor_hint: Option<&str>,
) -> Result<Placement> {
    if monitors.is_empty() {
        return Err(anyhow!("no monitors were reported by the display server"));
    }

    let mut monitor_index: Option<usize> = None;
    let hint = cursor
        .and_then(|point| point.monitor.as_deref())
        .or(monitor_hint);
    if let Some(hint) = hint {
        monitor_index = monitors
            .iter()
            .position(|monitor| monitor.name.as_deref() == Some(hint));
    }
    if monitor_index.is_none() {
        if let Some(point) = cursor {
            monitor_index = monitors
                .iter()
                .position(|monitor| monitor.contains(point.x, point.y));
        }
    }
    let index = monitor_index
        .or_else(|| monitors.iter().position(|monitor| monitor.primary))
        .unwrap_or(0);
    let monitor = &monitors[index];

    let (center_x, center_y) = match (position, cursor) {
        (Position::Cursor, Some(point)) => (point.x, point.y),
        _ => (
            monitor.x + monitor.width / 2.0,
            monitor.y + monitor.height / 2.0,
        ),
    };

    let max_x = (monitor.x + monitor.width - window_size).max(monitor.x);
    let max_y = (monitor.y + monitor.height - window_size).max(monitor.y);
    let global_x = (center_x - window_size / 2.0).clamp(monitor.x, max_x);
    let global_y = (center_y - window_size / 2.0).clamp(monitor.y, max_y);

    Ok(Placement {
        monitor_index: index,
        global_x,
        global_y,
        rel_x: global_x - monitor.x,
        rel_y: global_y - monitor.y,
        monitor_name: monitor.name.clone(),
    })
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use gtk::gdk;
    use gtk::prelude::*;
    use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

    pub fn init(window: &WebviewWindow) -> WindowPlatform {
        let display = gdk::Display::default();
        let is_wayland = display
            .as_ref()
            .map(|display| {
                display
                    .type_()
                    .name()
                    .to_string()
                    .to_lowercase()
                    .contains("wayland")
            })
            .unwrap_or(false);
        log_debug!(
            "GDK display={:?}, backend={}",
            display.as_ref().map(|d| d.type_().name().to_string()),
            if is_wayland { "wayland" } else { "x11" }
        );
        if !is_wayland {
            return WindowPlatform::X11;
        }
        match init_layer_shell(window) {
            Ok(()) => {
                log_info!("initialized gtk-layer-shell window (overlay, keyboard mode exclusive, namespace rotary)");
                WindowPlatform::LayerShell
            }
            Err(error) => {
                log_error!(
                    "gtk-layer-shell initialization failed: {error:#}; falling back to a normal Wayland window"
                );
                WindowPlatform::WaylandFallback
            }
        }
    }

    fn init_layer_shell(window: &WebviewWindow) -> Result<()> {
        let gtk_window = window.gtk_window()?;
        if !gtk_layer_shell::is_supported() {
            return Err(anyhow!(
                "the compositor does not support wlr-layer-shell (gtk_layer_is_supported = false)"
            ));
        }
        // Must run before the GTK window is first realized/mapped.
        gtk_window.init_layer_shell();
        gtk_window.set_namespace("rotary");
        gtk_window.set_layer(Layer::Overlay);
        gtk_window.set_anchor(Edge::Top, true);
        gtk_window.set_anchor(Edge::Left, true);
        gtk_window.set_anchor(Edge::Right, false);
        gtk_window.set_anchor(Edge::Bottom, false);
        gtk_window.set_exclusive_zone(-1);
        gtk_window.set_keyboard_mode(KeyboardMode::Exclusive);
        Ok(())
    }

    pub fn place(
        window: &WebviewWindow,
        platform: WindowPlatform,
        position: Position,
        window_size: f64,
        cursor_command: Option<&str>,
        config_dir: &Path,
    ) -> Result<PlacementSummary> {
        let display = gdk::Display::default().ok_or_else(|| anyhow!("no GDK display"))?;
        let monitors = gdk_monitors(&display)?;

        let cursor = if position == Position::Cursor {
            let from_command = cursor_from_command(cursor_command, config_dir);
            match platform {
                // Wayland deliberately does not expose a global pointer position.
                WindowPlatform::LayerShell | WindowPlatform::WaylandFallback => from_command,
                _ => from_command.or_else(|| gdk_cursor(&display)),
            }
        } else {
            None
        };

        if position == Position::Cursor && cursor.is_none() {
            log_warn!(
                "position=\"cursor\" but no cursor position is available ({}); falling back to the monitor center",
                if platform == WindowPlatform::LayerShell {
                    "Wayland cannot query the pointer; configure general.cursor_command"
                } else {
                    "pointer query failed"
                }
            );
        }

        let placement = compute_placement(&monitors, window_size, position, cursor.as_ref(), None)?;
        let summary = PlacementSummary {
            x: placement.global_x,
            y: placement.global_y,
            monitor: placement.monitor_name.clone(),
            relative: platform == WindowPlatform::LayerShell,
        };

        match platform {
            WindowPlatform::LayerShell => {
                let gtk_window = window.gtk_window()?;
                // GTK's frame clock can freeze when a layer-shell window or
                // its webview has no size request (gtk-layer-shell issue #114,
                // fixed by setting a size request). Without this the surface
                // maps but only attaches a null buffer, so nothing is painted.
                let size = window_size.round() as i32;
                gtk_window.set_size_request(size, size);
                if let Some(monitor) = display.monitor(placement.monitor_index as i32) {
                    gtk_window.set_monitor(&monitor);
                } else {
                    log_warn!(
                        "GDK monitor index {} is unavailable; leaving monitor choice to the compositor",
                        placement.monitor_index
                    );
                }
                gtk_window.set_layer_shell_margin(Edge::Left, placement.rel_x.round() as i32);
                gtk_window.set_layer_shell_margin(Edge::Top, placement.rel_y.round() as i32);
                log_debug!(
                    "layer-shell margins: left={}, top={} (monitor {:?})",
                    placement.rel_x.round() as i32,
                    placement.rel_y.round() as i32,
                    placement.monitor_name
                );
                Ok(summary)
            }
            WindowPlatform::X11 => {
                window.set_position(tauri::LogicalPosition::new(
                    placement.global_x,
                    placement.global_y,
                ))?;
                log_debug!(
                    "X11 window position: x={}, y={} on {:?}",
                    placement.global_x,
                    placement.global_y,
                    placement.monitor_name
                );
                Ok(summary)
            }
            WindowPlatform::WaylandFallback => {
                log_warn!(
                    "normal Wayland windows cannot choose their own position; skipping set_position (monitor {:?})",
                    placement.monitor_name
                );
                Ok(summary)
            }
            WindowPlatform::Native => Err(anyhow!("unexpected platform variant on Linux")),
        }
    }

    pub fn after_show(window: &WebviewWindow, platform: WindowPlatform) -> Result<()> {
        let gtk_window = window.gtk_window()?;
        let layer_window = gtk_window.is_layer_window();
            log_debug!(
                "GTK after show: visible={}, mapped={}, realized={}, layer_window={}, size={:?}",
                gtk_window.is_visible(),
                gtk_window.is_mapped(),
                gtk_window.is_realized(),
                layer_window,
                gtk_window.size()
            );
        if platform == WindowPlatform::LayerShell {
            if !layer_window {
                log_error!("gtk-layer-shell did not attach a layer surface to the window");
            }
            // Map immediately on the main thread instead of waiting for the
            // queued window request. This is a no-op if Tauri already showed it.
            gtk_window.show_all();
            log_debug!(
                "GTK after direct show_all: visible={}, mapped={}, realized={}",
                gtk_window.is_visible(),
                gtk_window.is_mapped(),
                gtk_window.is_realized()
            );
        }
        Ok(())
    }

    fn gdk_monitors(display: &gdk::Display) -> Result<Vec<MonitorInfo>> {
        let primary = display.primary_monitor();
        let mut monitors = Vec::new();
        for index in 0..display.n_monitors() {
            let Some(monitor) = display.monitor(index) else {
                continue;
            };
            let geometry = monitor.geometry();
            monitors.push(MonitorInfo {
                name: monitor.model().map(|value| value.to_string()),
                x: geometry.x() as f64,
                y: geometry.y() as f64,
                width: geometry.width() as f64,
                height: geometry.height() as f64,
                primary: primary
                    .as_ref()
                    .map(|candidate| candidate == &monitor)
                    .unwrap_or(false),
            });
        }
        Ok(monitors)
    }

    fn gdk_cursor(display: &gdk::Display) -> Option<CursorPoint> {
        let seat = display.default_seat()?;
        let pointer = seat.pointer()?;
        let (_, x, y) = pointer.position();
        let monitor = display
            .monitor_at_point(x, y)
            .and_then(|monitor| monitor.model())
            .map(|value| value.to_string());
        Some(CursorPoint {
            x: x as f64,
            y: y as f64,
            monitor,
        })
    }
}

#[cfg(not(target_os = "linux"))]
mod native {
    use super::*;
    use tauri::LogicalPosition;

    pub fn place(
        window: &WebviewWindow,
        position: Position,
        window_size: f64,
        cursor_command: Option<&str>,
        config_dir: &Path,
    ) -> Result<PlacementSummary> {
        let monitors = logical_monitors(window)?;
        let cursor = if position == Position::Cursor {
            cursor_from_command(cursor_command, config_dir)
                .or_else(|| platform_cursor(window))
        } else {
            None
        };
        if position == Position::Cursor && cursor.is_none() {
            log_warn!("position=\"cursor\" but the platform cursor query failed; falling back to the monitor center");
        }
        let placement = compute_placement(&monitors, window_size, position, cursor.as_ref(), None)?;
        window.set_position(LogicalPosition::new(placement.global_x, placement.global_y))?;
        log_debug!(
            "native window position: x={}, y={} on {:?}",
            placement.global_x,
            placement.global_y,
            placement.monitor_name
        );
        Ok(PlacementSummary {
            x: placement.global_x,
            y: placement.global_y,
            monitor: placement.monitor_name,
            relative: false,
        })
    }

    fn logical_monitors(window: &WebviewWindow) -> Result<Vec<MonitorInfo>> {
        let primary = window.primary_monitor().ok().flatten();
        let mut monitors = Vec::new();
        for monitor in window.available_monitors()? {
            let scale = monitor.scale_factor();
            let position = monitor.position();
            let size = monitor.size();
            let name = monitor.name().map(|value| value.to_string());
            let is_primary = primary
                .as_ref()
                .map(|candidate| candidate.name() == monitor.name())
                .unwrap_or(false);
            monitors.push(MonitorInfo {
                name,
                x: position.x as f64 / scale,
                y: position.y as f64 / scale,
                width: size.width as f64 / scale,
                height: size.height as f64 / scale,
                primary: is_primary,
            });
        }
        Ok(monitors)
    }

    #[cfg(target_os = "windows")]
    fn platform_cursor(window: &WebviewWindow) -> Option<CursorPoint> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut point = POINT { x: 0, y: 0 };
        let result = unsafe { GetCursorPos(&mut point) };
        if result == 0 {
            return None;
        }
        // GetCursorPos returns physical pixels; Tauri monitors are physical too.
        // Convert to the logical space used for placement with the scale factor
        // of the monitor under the cursor.
        let mut scale = window.scale_factor().ok().unwrap_or(1.0);
        if let Ok(monitors) = window.available_monitors() {
            for monitor in monitors {
                let position = monitor.position();
                let size = monitor.size();
                if point.x >= position.x
                    && point.x < position.x + size.width as i32
                    && point.y >= position.y
                    && point.y < position.y + size.height as i32
                {
                    scale = monitor.scale_factor();
                    break;
                }
            }
        }
        Some(CursorPoint {
            x: point.x as f64 / scale,
            y: point.y as f64 / scale,
            monitor: None,
        })
    }

    #[cfg(target_os = "macos")]
    fn platform_cursor(_window: &WebviewWindow) -> Option<CursorPoint> {
        use core_graphics::event::{CGEvent, CGEventSource, CGEventSourceStateID};

        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok()?;
        let event = CGEvent::new(source).ok()?;
        let location = event.location();
        Some(CursorPoint {
            x: location.x,
            y: location.y,
            monitor: None,
        })
    }
}
