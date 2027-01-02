use std::sync::mpsc::Sender;

use gtk::gdk_pixbuf::prelude::*;
use gtk4 as gtk;
use ksni::blocking::TrayMethods;

const ICON_PNG: &[u8] = include_bytes!("../../contrib/desktop/dev.odeyoh.Settings.png");
const APP_ICON_NAME: &str = "dev.odeyoh.Settings";
/// Adwaita-style success green used behind the icon while recording.
pub(crate) const RECORDING_BACKGROUND_RGB: [u8; 3] = [46, 194, 126];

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
    idle_icons: Vec<ksni::Icon>,
    recording_icons: Vec<ksni::Icon>,
    recording: bool,
}

impl SettingsTray {
    pub(crate) fn new(
        actions: Sender<TrayAction>,
        idle_icons: Vec<ksni::Icon>,
        recording_icons: Vec<ksni::Icon>,
    ) -> Self {
        Self {
            actions,
            idle_icons,
            recording_icons,
            recording: false,
        }
    }

    pub(crate) fn set_recording(&mut self, recording: bool) {
        self.recording = recording;
    }

    fn current_icons(&self) -> &[ksni::Icon] {
        if self.recording {
            &self.recording_icons
        } else {
            &self.idle_icons
        }
    }
}

impl ksni::Tray for SettingsTray {
    fn id(&self) -> String {
        "odeyoh-settings".to_owned()
    }

    fn title(&self) -> String {
        if self.recording {
            "odeyoh (recording)".to_owned()
        } else {
            "odeyoh".to_owned()
        }
    }

    fn icon_name(&self) -> String {
        if self.recording {
            // COSMIC's status-area prefers IconName over IconPixmap. Clear it
            // while recording so hosts render the green-backed pixmap.
            String::new()
        } else {
            APP_ICON_NAME.to_owned()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.current_icons().to_vec()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: self.icon_name(),
            icon_pixmap: self.current_icons().to_vec(),
            title: self.title(),
            description: if self.recording {
                "Recording — listening for dictation".to_owned()
            } else {
                "Local dictation settings and status".to_owned()
            },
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
    let idle_icons = tray_icon_pixmaps(None);
    let recording_icons = tray_icon_pixmaps(Some(RECORDING_BACKGROUND_RGB));
    SettingsTray::new(actions, idle_icons, recording_icons)
        .spawn()
        .map_err(|error| error.to_string())
}

fn tray_icon_pixmaps(background: Option<[u8; 3]>) -> Vec<ksni::Icon> {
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
            icons.push(match background {
                Some(background) => recording_icon(&icon, background),
                None => icon,
            });
        }
    }
    icons
}

/// Composite an ARGB32 icon over an opaque background color.
pub(crate) fn recording_icon(icon: &ksni::Icon, background: [u8; 3]) -> ksni::Icon {
    if icon.data.len() % 4 != 0 {
        return icon.clone();
    }
    let mut data = Vec::with_capacity(icon.data.len());
    let blend = |channel: u8, background: u8, alpha: u32| -> u8 {
        ((u32::from(channel) * alpha + u32::from(background) * (255 - alpha) + 127) / 255) as u8
    };
    for pixel in icon.data.chunks_exact(4) {
        let alpha = u32::from(pixel[0]);
        match alpha {
            0 => data.extend_from_slice(&[255, background[0], background[1], background[2]]),
            255 => data.extend_from_slice(pixel),
            _ => data.extend_from_slice(&[
                255,
                blend(pixel[1], background[0], alpha),
                blend(pixel[2], background[1], alpha),
                blend(pixel[3], background[2], alpha),
            ]),
        }
    }
    ksni::Icon {
        width: icon.width,
        height: icon.height,
        data,
    }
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
        (SettingsTray::new(tx, Vec::new(), Vec::new()), rx)
    }

    fn tiny_icon(data: Vec<u8>) -> ksni::Icon {
        ksni::Icon {
            width: 1,
            height: 1,
            data,
        }
    }

    fn assert_icons_eq(actual: &[ksni::Icon], expected: &[ksni::Icon]) {
        assert_eq!(actual.len(), expected.len());
        for (actual, expected) in actual.iter().zip(expected) {
            assert_eq!(actual.width, expected.width);
            assert_eq!(actual.height, expected.height);
            assert_eq!(actual.data, expected.data);
        }
    }

    #[test]
    fn set_recording_switches_icon_pixmap_title_and_tooltip() {
        let (tx, _rx) = channel();
        let idle = vec![tiny_icon(vec![255, 1, 2, 3])];
        let recording = vec![tiny_icon(vec![255, 46, 194, 126])];
        let mut tray = SettingsTray::new(tx, idle.clone(), recording.clone());

        assert_icons_eq(&tray.icon_pixmap(), &idle);
        assert_eq!(tray.title(), "odeyoh");
        assert!(tray.tool_tip().description.contains("dictation"));

        tray.set_recording(true);
        assert_icons_eq(&tray.icon_pixmap(), &recording);
        assert_eq!(tray.icon_name(), "");
        assert_eq!(tray.title(), "odeyoh (recording)");
        let tooltip = tray.tool_tip();
        assert!(
            tooltip
                .description
                .to_ascii_lowercase()
                .contains("listening"),
            "{}",
            tooltip.description
        );
        assert_icons_eq(&tooltip.icon_pixmap, &recording);

        tray.set_recording(false);
        assert_icons_eq(&tray.icon_pixmap(), &idle);
        assert_eq!(tray.icon_name(), "dev.odeyoh.Settings");
        assert_eq!(tray.title(), "odeyoh");
        assert_icons_eq(&tray.tool_tip().icon_pixmap, &idle);
    }

    #[test]
    fn recording_icon_composites_alpha_over_the_background() {
        let source = ksni::Icon {
            width: 3,
            height: 1,
            data: vec![
                0, 0, 0, 0, // transparent
                255, 10, 20, 30, // opaque
                128, 255, 0, 0, // half-transparent red
            ],
        };
        let result = recording_icon(&source, RECORDING_BACKGROUND_RGB);
        assert_eq!(result.width, 3);
        assert_eq!(result.height, 1);
        assert_eq!(
            result.data,
            vec![
                255, 46, 194, 126, // background through transparent pixel
                255, 10, 20, 30, // opaque pixel unchanged
                255, 151, 97, 63, // blended red over green
            ]
        );
    }

    #[test]
    fn tray_icon_pixmaps_include_a_green_backed_recording_variant() {
        let idle = tray_icon_pixmaps(None);
        let recording = tray_icon_pixmaps(Some(RECORDING_BACKGROUND_RGB));
        assert_eq!(idle.len(), 2);
        assert_eq!(recording.len(), 2);
        assert_eq!(idle[0].width, 64);
        assert_eq!(idle[1].width, 32);
        assert_ne!(idle[0].data, recording[0].data);
        // The source icon has transparent corners, so the recording variant
        // shows the opaque green background there.
        assert_eq!(&recording[0].data[..4], &[255, 46, 194, 126]);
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
