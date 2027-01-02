use std::sync::mpsc::Sender;

use gtk::gdk_pixbuf::prelude::*;
use gtk4 as gtk;
use ksni::blocking::TrayMethods;

const ICON_PNG: &[u8] = include_bytes!("../../contrib/desktop/dev.odeyoh.Settings.png");
const APP_ICON_NAME: &str = "dev.odeyoh.Settings";

/// Actions requested from the StatusNotifierItem panel icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayAction {
    Show,
    ToggleDictation,
    CancelDictation,
    Quit,
}

/// StatusNotifierItem state for the panel icon.
pub(crate) struct SettingsTray {
    actions: Sender<TrayAction>,
    icons: Vec<ksni::Icon>,
}

impl SettingsTray {
    pub(crate) fn new(actions: Sender<TrayAction>, icons: Vec<ksni::Icon>) -> Self {
        Self { actions, icons }
    }
}

impl ksni::Tray for SettingsTray {
    fn id(&self) -> String {
        "odeyoh-settings".to_owned()
    }

    fn title(&self) -> String {
        "odeyoh".to_owned()
    }

    fn icon_name(&self) -> String {
        APP_ICON_NAME.to_owned()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: APP_ICON_NAME.to_owned(),
            icon_pixmap: self.icons.clone(),
            title: "odeyoh".to_owned(),
            description: "Local dictation settings and status".to_owned(),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.actions.send(TrayAction::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let item = |label: &str, icon_name: &str, action: TrayAction| -> ksni::MenuItem<Self> {
            let actions = self.actions.clone();
            ksni::menu::StandardItem {
                label: label.to_owned(),
                icon_name: icon_name.to_owned(),
                activate: Box::new(move |_tray: &mut Self| {
                    let _ = actions.send(action);
                }),
                ..Default::default()
            }
            .into()
        };

        vec![
            item(
                "Open settings",
                "preferences-system-symbolic",
                TrayAction::Show,
            ),
            item(
                "Start / stop dictation",
                "audio-input-microphone-symbolic",
                TrayAction::ToggleDictation,
            ),
            item(
                "Cancel dictation",
                "process-stop-symbolic",
                TrayAction::CancelDictation,
            ),
            ksni::MenuItem::Separator,
            item("Quit", "application-exit-symbolic", TrayAction::Quit),
        ]
    }
}

/// Spawn the StatusNotifierItem panel icon in the background.
pub(crate) fn spawn_tray(
    actions: Sender<TrayAction>,
) -> Result<ksni::blocking::Handle<SettingsTray>, String> {
    SettingsTray::new(actions, tray_icon_pixmaps())
        .spawn()
        .map_err(|error| error.to_string())
}

fn tray_icon_pixmaps() -> Vec<ksni::Icon> {
    let mut icons = Vec::new();
    let loader = gtk::gdk_pixbuf::PixbufLoader::new();
    if loader.write(ICON_PNG).is_err() || loader.close().is_err() {
        return icons;
    }
    let Some(original) = loader.pixbuf() else {
        return icons;
    };
    for size in [64, 32] {
        let scaled = original
            .scale_simple(size, size, gtk::gdk_pixbuf::InterpType::Bilinear)
            .unwrap_or_else(|| original.clone());
        let bytes = scaled.read_pixel_bytes();
        if let Some(icon) = argb_pixmap(
            scaled.width(),
            scaled.height(),
            scaled.rowstride(),
            scaled.n_channels(),
            bytes.as_ref(),
        ) {
            icons.push(icon);
        }
    }
    icons
}

/// Convert row-strided RGBA/RGB pixels to the ARGB32 format ksni expects.
pub(crate) fn argb_pixmap(
    width: i32,
    height: i32,
    rowstride: i32,
    channels: i32,
    pixels: &[u8],
) -> Option<ksni::Icon> {
    if width <= 0 || height <= 0 || rowstride <= 0 || !matches!(channels, 3 | 4) {
        return None;
    }
    let width_usize = usize::try_from(width).ok()?;
    let height_usize = usize::try_from(height).ok()?;
    let rowstride_usize = usize::try_from(rowstride).ok()?;
    let channels_usize = usize::try_from(channels).ok()?;
    let row_bytes = width_usize.checked_mul(channels_usize)?;
    if row_bytes > rowstride_usize {
        return None;
    }
    let required = rowstride_usize.checked_mul(height_usize)?;
    if pixels.len() < required {
        return None;
    }
    let mut data = Vec::with_capacity(width_usize.checked_mul(height_usize)?.checked_mul(4)?);
    for row in 0..height_usize {
        let start = row * rowstride_usize;
        let row_pixels = &pixels[start..start + row_bytes];
        for pixel in row_pixels.chunks_exact(channels_usize) {
            if channels_usize == 4 {
                data.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
            } else {
                data.extend_from_slice(&[255, pixel[0], pixel[1], pixel[2]]);
            }
        }
    }
    Some(ksni::Icon {
        width,
        height,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::Tray;
    use std::sync::mpsc::{Receiver, channel};

    fn tray() -> (SettingsTray, Receiver<TrayAction>) {
        let (tx, rx) = channel();
        (SettingsTray::new(tx, Vec::new()), rx)
    }

    #[test]
    fn tray_metadata_uses_the_odeyoh_app_identity() {
        let (tray, _rx) = tray();
        assert_eq!(tray.id(), "odeyoh-settings");
        assert_eq!(tray.title(), "odeyoh");
        assert_eq!(tray.icon_name(), "dev.odeyoh.Settings");
        let tooltip = tray.tool_tip();
        assert_eq!(tooltip.title, "odeyoh");
        assert!(
            tooltip
                .description
                .to_ascii_lowercase()
                .contains("dictation"),
            "{}",
            tooltip.description
        );
        assert_eq!(tooltip.icon_name, "dev.odeyoh.Settings");
    }

    #[test]
    fn activate_sends_a_show_request() {
        let (mut tray, rx) = tray();
        tray.activate(10, 20);
        assert_eq!(rx.try_recv().unwrap(), TrayAction::Show);
    }

    #[test]
    fn menu_exposes_open_toggle_cancel_and_quit_actions() {
        let (mut tray, rx) = tray();
        let menu = tray.menu();
        let labels: Vec<&str> = menu
            .iter()
            .filter_map(|item| match item {
                ksni::MenuItem::Standard(item) => Some(item.label.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            vec![
                "Open settings",
                "Start / stop dictation",
                "Cancel dictation",
                "Quit"
            ]
        );
        for item in menu {
            if let ksni::MenuItem::Standard(item) = item {
                (item.activate)(&mut tray);
            }
        }
        let actions: Vec<TrayAction> = rx.try_iter().collect();
        assert_eq!(
            actions,
            vec![
                TrayAction::Show,
                TrayAction::ToggleDictation,
                TrayAction::CancelDictation,
                TrayAction::Quit
            ]
        );
    }

    #[test]
    fn argb_pixmap_converts_rgba_pixels() {
        let pixels = [255, 0, 0, 255, 0, 255, 0, 128];
        let icon = argb_pixmap(2, 1, 8, 4, &pixels).unwrap();
        assert_eq!(icon.width, 2);
        assert_eq!(icon.height, 1);
        assert_eq!(icon.data, vec![255, 255, 0, 0, 128, 0, 255, 0]);
    }

    #[test]
    fn argb_pixmap_converts_rgb_pixels_and_respects_rowstride_padding() {
        let pixels = [
            10, 20, 30, 1, 2, 3, 0, 0, 0, // row 0 + 3 padding bytes
            40, 50, 60, 4, 5, 6, 0, 0, 0, // row 1 + 3 padding bytes
        ];
        let icon = argb_pixmap(2, 2, 9, 3, &pixels).unwrap();
        assert_eq!(icon.width, 2);
        assert_eq!(icon.height, 2);
        assert_eq!(
            icon.data,
            vec![255, 10, 20, 30, 255, 1, 2, 3, 255, 40, 50, 60, 255, 4, 5, 6]
        );
    }

    #[test]
    fn argb_pixmap_rejects_invalid_dimensions_or_pixels() {
        assert!(argb_pixmap(0, 1, 4, 4, &[0, 0, 0, 0]).is_none());
        assert!(argb_pixmap(1, 0, 4, 4, &[0, 0, 0, 0]).is_none());
        assert!(argb_pixmap(1, 1, 4, 2, &[0, 0, 0, 0]).is_none());
        assert!(argb_pixmap(2, 1, 8, 4, &[0, 0, 0, 0]).is_none());
        assert!(argb_pixmap(1, 1, 4, 4, &[0, 0, 0]).is_none());
        assert!(argb_pixmap(1, 1, 2, 4, &[0, 0, 0, 0]).is_none());
    }
}
