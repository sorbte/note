//! Native tray icon / menu built with `tray-icon` + `muda`.
//!
//! The icon is drawn in code as RGBA (no external resources). Tray creation can
//! fail in headless/CI environments; [`TrayHost::create`] returns an error and
//! the app keeps working without a tray. Events are polled from the global
//! `muda` / `tray-icon` channels on the UI thread (never blocking).

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Actions requested through the tray icon/menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    OpenWindow,
    ToggleNotifications,
    Exit,
}

/// Draw the tray icon as premultiplied? No: `Icon::from_rgba` expects RGBA
/// (non-premultiplied) bytes. Returns `size * size * 4` bytes.
pub fn tray_icon_rgba(size: u32) -> Vec<u8> {
    let mut data = vec![0u8; (size * size * 4) as usize];
    if size == 0 {
        return data;
    }
    let s = size as f32;
    let corner = s * 0.22;
    let accent = (47u8, 111u8, 237u8);
    let accent_dark = (28u8, 78u8, 190u8);
    let paper = (250u8, 250u8, 252u8);
    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded-square coverage.
            let cx = fx.clamp(corner, s - corner);
            let cy = fy.clamp(corner, s - corner);
            let dist = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
            if dist > corner {
                continue;
            }
            let t = (fy / s).clamp(0.0, 1.0);
            let mut color = [
                (accent.0 as f32 * (1.0 - t) + accent_dark.0 as f32 * t) as u8,
                (accent.1 as f32 * (1.0 - t) + accent_dark.1 as f32 * t) as u8,
                (accent.2 as f32 * (1.0 - t) + accent_dark.2 as f32 * t) as u8,
                255u8,
            ];
            // Sheet of paper in the middle.
            let px0 = s * 0.26;
            let px1 = s * 0.74;
            let py0 = s * 0.20;
            let py1 = s * 0.80;
            let paper_r = s * 0.06;
            let inside_paper = fx >= px0
                && fx <= px1
                && fy >= py0
                && fy <= py1
                && rounded_rect_contains(fx, fy, px0, py0, px1, py1, paper_r);
            if inside_paper {
                color = [paper.0, paper.1, paper.2, 255];
                // Three "text" lines on the paper (accent colored).
                let line_x0 = s * 0.34;
                let line_x1 = s * 0.66;
                let line_h = (s * 0.055).max(1.0);
                for (idx, ly) in [0.36f32, 0.50, 0.64].into_iter().enumerate() {
                    let ly = ly * s;
                    let x_end = if idx == 2 { s * 0.56 } else { line_x1 };
                    if fx >= line_x0 && fx <= x_end && (fy - ly).abs() <= line_h * 0.5 {
                        color = [accent.0, accent.1, accent.2, 255];
                    }
                }
            }
            let idx = ((y * size + x) * 4) as usize;
            data[idx] = color[0];
            data[idx + 1] = color[1];
            data[idx + 2] = color[2];
            data[idx + 3] = color[3];
        }
    }
    data
}

fn rounded_rect_contains(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    let cx = fx.clamp(x0 + r, x1 - r);
    let cy = fy.clamp(y0 + r, y1 - r);
    (fx - cx).powi(2) + (fy - cy).powi(2) <= r * r
}

/// Owned tray icon and menu items. Dropping removes the icon.
pub struct TrayHost {
    tray: TrayIcon,
    open_item: MenuItem,
    http_status_item: MenuItem,
    patrol_status_item: MenuItem,
    pause_item: MenuItem,
    exit_item: MenuItem,
    last_http: String,
    last_patrol: String,
    last_paused: Option<bool>,
    last_tooltip: String,
}

impl TrayHost {
    /// Create the tray icon and menu. Must be called on the UI/main thread.
    pub fn create() -> Result<Self, String> {
        let menu = Menu::new();
        let open_item = MenuItem::new("打开窗口", true, None);
        let http_status_item = MenuItem::new("HTTP MCP：未运行", false, None);
        let patrol_status_item = MenuItem::new("后台巡检：未启用", false, None);
        let pause_item = MenuItem::new("暂停通知", true, None);
        let exit_item = MenuItem::new("退出", true, None);
        menu.append_items(&[
            &open_item,
            &PredefinedMenuItem::separator(),
            &http_status_item,
            &patrol_status_item,
            &PredefinedMenuItem::separator(),
            &pause_item,
            &exit_item,
        ])
        .map_err(|err| format!("创建托盘菜单失败：{err}"))?;

        let icon = Icon::from_rgba(tray_icon_rgba(32), 32, 32)
            .map_err(|err| format!("创建托盘图标失败：{err}"))?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("note")
            .with_icon(icon)
            .build()
            .map_err(|err| format!("创建系统托盘图标失败：{err}"))?;
        Ok(Self {
            tray,
            open_item,
            http_status_item,
            patrol_status_item,
            pause_item,
            exit_item,
            last_http: "未运行".to_string(),
            last_patrol: "未启用".to_string(),
            last_paused: None,
            last_tooltip: "note".to_string(),
        })
    }

    /// Drain pending menu / tray click events into actions.
    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == *self.open_item.id() {
                actions.push(TrayAction::OpenWindow);
            } else if event.id == *self.pause_item.id() {
                actions.push(TrayAction::ToggleNotifications);
            } else if event.id == *self.exit_item.id() {
                actions.push(TrayAction::Exit);
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            match event {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => actions.push(TrayAction::OpenWindow),
                _ => {}
            }
        }
        actions
    }

    /// Update status lines and the pause/resume label when they changed.
    /// Returns false when the OS tray rejected an update, so the caller can
    /// degrade to "no tray" instead of hiding the window without an entry point.
    pub fn update_status(
        &mut self,
        http_text: &str,
        patrol_text: &str,
        paused: bool,
        tooltip: &str,
    ) -> bool {
        if self.last_http != http_text {
            self.http_status_item
                .set_text(format!("HTTP MCP：{http_text}"));
            self.last_http = http_text.to_string();
        }
        if self.last_patrol != patrol_text {
            self.patrol_status_item
                .set_text(format!("后台巡检：{patrol_text}"));
            self.last_patrol = patrol_text.to_string();
        }
        if self.last_paused != Some(paused) {
            self.pause_item.set_text(if paused {
                "继续通知"
            } else {
                "暂停通知"
            });
            self.last_paused = Some(paused);
        }
        if self.last_tooltip != tooltip && self.tray.set_tooltip(Some(tooltip)).is_err() {
            return false;
        }
        self.last_tooltip = tooltip.to_string();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_is_drawn_as_valid_rgba() {
        for size in [16u32, 32, 48] {
            let rgba = tray_icon_rgba(size);
            assert_eq!(rgba.len(), (size * size * 4) as usize);
            let opaque = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] == 255)
                .count();
            assert!(
                opaque > (size * size / 4) as usize,
                "icon should have opaque pixels"
            );
            // Transparent rounded corners exist.
            assert_eq!(rgba[3], 0, "top-left corner is transparent");
            // Inside the white paper (not on a text line) the pixel is paper white.
            let px = ((size as f32 * 0.30) as u32).min(size - 1);
            let py = ((size as f32 * 0.27) as u32).min(size - 1);
            let paper_px = ((py * size + px) * 4) as usize;
            assert_eq!(rgba[paper_px], 250);
            assert_eq!(rgba[paper_px + 3], 255);
            // Center is opaque (paper or an accent text line).
            let center = (((size / 2) * size + size / 2) * 4) as usize;
            assert_eq!(rgba[center + 3], 255);
        }
        assert!(tray_icon_rgba(0).is_empty());
    }

    #[test]
    fn tray_action_is_copy_and_comparable() {
        let actions = [
            TrayAction::OpenWindow,
            TrayAction::ToggleNotifications,
            TrayAction::Exit,
        ];
        assert_eq!(actions[0], TrayAction::OpenWindow);
        assert_ne!(actions[1], TrayAction::Exit);
    }
}
