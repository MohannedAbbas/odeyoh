use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::Duration;

use adw::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

use odeyoh_core::Language;
use odeyoh_models::ModelStore;
use odeyohd::Command;

use crate::config::{self, DaemonConfig, EngineChoice, SinkChoice, SystemdService};
use crate::daemon::{self, SocketControl, StatusSnapshot};
use crate::models;
use crate::tray::{self, SettingsTray, TrayAction};

const APP_ID: &str = "dev.odeyoh.Settings";

struct ModelWidgets {
    row: adw::ActionRow,
    status: gtk::Label,
}

struct UiState {
    control: Option<SocketControl>,
    socket_error: Option<String>,
    status_row: adw::ActionRow,
    status_icon: gtk::Image,
    primary_button: gtk::Button,
    cancel_button: gtk::Button,
    model_rows: Vec<ModelWidgets>,
    model_store: Option<ModelStore>,
    config_path: Option<PathBuf>,
    language_row: adw::ComboRow,
    engine_row: adw::ComboRow,
    sink_row: adw::ComboRow,
    punctuation_row: adw::SwitchRow,
    model_entry: adw::EntryRow,
    device_entry: adw::EntryRow,
    cache_entry: adw::EntryRow,
    toast_overlay: adw::ToastOverlay,
    last_snapshot: Option<StatusSnapshot>,
    tray_handle: Option<ksni::blocking::Handle<SettingsTray>>,
    tray_recording: Option<bool>,
}

/// Launch the GTK4/libadwaita settings window.
pub fn run(socket: Option<PathBuf>, config_path: Option<PathBuf>) -> Result<(), String> {
    let app = adw::Application::builder().application_id(APP_ID).build();
    let window: Rc<RefCell<Option<adw::ApplicationWindow>>> = Rc::new(RefCell::new(None));
    app.connect_activate(move |app| {
        if let Some(existing) = window.borrow().as_ref() {
            existing.present();
            return;
        }
        let created = build_window(app, socket.clone(), config_path.clone());
        *window.borrow_mut() = Some(created);
    });
    // Our clap parser already handled `--socket` and `--config`; do not let
    // GTK/GApplication parse the process arguments a second time.
    app.run_with_args::<&str>(&[]);
    Ok(())
}

fn build_window(
    app: &adw::Application,
    socket: Option<PathBuf>,
    config_path: Option<PathBuf>,
) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("odeyoh")
        .default_width(620)
        .default_height(780)
        .build();

    let header = adw::HeaderBar::new();
    let title = gtk::Label::new(Some("odeyoh"));
    title.add_css_class("title");
    header.set_title_widget(Some(&title));
    let hide_to_panel_button = gtk::Button::from_icon_name("window-minimize-symbolic");
    hide_to_panel_button.set_tooltip_text(Some("Hide to panel"));
    hide_to_panel_button.add_css_class("flat");
    hide_to_panel_button.set_visible(false);
    header.pack_start(&hide_to_panel_button);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));
    window.set_content(Some(&toast_overlay));

    let page = adw::PreferencesPage::new();
    toolbar.set_content(Some(&page));

    let (resolved_config_path, loaded_config, config_problem) = resolve_config(config_path);

    // --- Dictation status and controls -----------------------------------
    let status_group = adw::PreferencesGroup::builder().title("Dictation").build();
    let status_row = adw::ActionRow::builder().title("Checking odeyohd…").build();
    let status_icon = gtk::Image::from_icon_name("dialog-information-symbolic");
    status_row.add_prefix(&status_icon);
    status_group.add(&status_row);

    let actions = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .halign(gtk::Align::Center)
        .build();
    let primary_button = gtk::Button::with_label("Start dictation");
    primary_button.add_css_class("suggested-action");
    primary_button.add_css_class("pill");
    let cancel_button = gtk::Button::with_label("Cancel");
    cancel_button.add_css_class("pill");
    cancel_button.set_sensitive(false);
    let refresh_button = gtk::Button::from_icon_name("view-refresh-symbolic");
    refresh_button.set_tooltip_text(Some("Refresh status"));
    actions.append(&primary_button);
    actions.append(&cancel_button);
    actions.append(&refresh_button);
    status_group.add(&actions);
    page.add(&status_group);

    // --- Models ----------------------------------------------------------
    let model_store = match loaded_config
        .model_cache
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(path) => Some(ModelStore::new(path)),
        None => ModelStore::from_env().ok(),
    };
    let models_group = adw::PreferencesGroup::builder()
        .title("Local models")
        .description(
            model_store
                .as_ref()
                .map(|store| format!("Cache: {}", models::cache_path(store).display()))
                .unwrap_or_else(|| "Model cache directory unavailable".to_owned()),
        )
        .build();
    let mut model_rows = Vec::new();
    match &model_store {
        Some(store) => {
            for summary in models::summaries(store) {
                let row = adw::ActionRow::builder()
                    .title(summary.title())
                    .subtitle(summary.detail())
                    .build();
                let status = gtk::Label::new(Some(summary.status_label()));
                status.add_css_class("caption");
                status.add_css_class(if summary.installed {
                    "success"
                } else {
                    "dim-label"
                });
                row.add_suffix(&status);
                models_group.add(&row);
                model_rows.push(ModelWidgets { row, status });
            }
        }
        None => {
            let row = adw::ActionRow::builder()
                .title("Model cache unavailable")
                .subtitle("Set ODEYOH_MODEL_CACHE, XDG_CACHE_HOME or HOME")
                .build();
            models_group.add(&row);
        }
    }
    page.add(&models_group);

    // --- Settings --------------------------------------------------------
    let config_group = adw::PreferencesGroup::builder()
        .title("odeyohd settings")
        .description("Saved to the user environment file; Apply restarts odeyohd.service.")
        .build();

    let config_error_row = adw::ActionRow::builder()
        .title("Configuration file problem")
        .build();
    config_error_row.set_visible(false);
    config_group.add(&config_error_row);

    let language_list = gtk::StringList::new(&["English (en)", "Spanish (es)"]);
    let language_row = adw::ComboRow::builder()
        .title("Language")
        .model(&language_list)
        .build();

    let engine_labels: Vec<&str> = EngineChoice::ALL
        .iter()
        .map(|engine| engine.label())
        .collect();
    let engine_list = gtk::StringList::new(&engine_labels);
    let engine_row = adw::ComboRow::builder()
        .title("ASR engine")
        .model(&engine_list)
        .build();

    let sink_labels: Vec<&str> = SinkChoice::ALL.iter().map(|sink| sink.label()).collect();
    let sink_list = gtk::StringList::new(&sink_labels);
    let sink_row = adw::ComboRow::builder()
        .title("Text delivery")
        .model(&sink_list)
        .build();

    let punctuation_row = adw::SwitchRow::builder()
        .title("Spoken punctuation")
        .subtitle("Convert spoken words such as \"comma\" or \"punto\"")
        .build();
    let model_entry = adw::EntryRow::builder()
        .title("Model path override")
        .build();
    let device_entry = adw::EntryRow::builder().title("Input device").build();
    let cache_entry = adw::EntryRow::builder()
        .title("Model cache directory")
        .build();

    config_group.add(&language_row);
    config_group.add(&engine_row);
    config_group.add(&sink_row);
    config_group.add(&punctuation_row);
    config_group.add(&model_entry);
    config_group.add(&device_entry);
    config_group.add(&cache_entry);

    let apply_button = gtk::Button::with_label("Save & restart odeyohd");
    apply_button.add_css_class("suggested-action");
    apply_button.add_css_class("pill");
    let apply_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .halign(gtk::Align::Center)
        .build();
    apply_box.append(&apply_button);
    config_group.add(&apply_box);
    page.add(&config_group);

    // --- Hotkey ----------------------------------------------------------
    let hotkey_group = adw::PreferencesGroup::builder()
        .title("Desktop shortcut")
        .description("Bind a custom shortcut to this command in your desktop settings.")
        .build();
    let toggle_command = toggle_command();
    let hotkey_row = adw::ActionRow::builder()
        .title("Hotkey command")
        .subtitle(&toggle_command)
        .build();
    let copy_button = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy_button.set_tooltip_text(Some("Copy command"));
    hotkey_row.add_suffix(&copy_button);
    hotkey_group.add(&hotkey_row);
    page.add(&hotkey_group);

    let command_for_copy = toggle_command.clone();
    copy_button.connect_clicked(move |_| {
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&command_for_copy);
        }
    });

    // --- Resolve socket and load settings --------------------------------
    let (control, socket_error) =
        match daemon::resolve_socket_with(socket, |key| std::env::var_os(key)) {
            Ok(path) => (Some(SocketControl::new(path)), None),
            Err(error) => (None, Some(error.to_string())),
        };

    language_row.set_selected(match loaded_config.language {
        Language::English => 0,
        Language::Spanish => 1,
    });
    engine_row.set_selected(
        EngineChoice::ALL
            .iter()
            .position(|engine| *engine == loaded_config.engine)
            .unwrap_or(0) as u32,
    );
    sink_row.set_selected(
        SinkChoice::ALL
            .iter()
            .position(|sink| *sink == loaded_config.sink)
            .unwrap_or(0) as u32,
    );
    punctuation_row.set_active(loaded_config.spoken_punctuation);
    model_entry.set_text(loaded_config.model.as_deref().unwrap_or(""));
    device_entry.set_text(loaded_config.device.as_deref().unwrap_or(""));
    cache_entry.set_text(loaded_config.model_cache.as_deref().unwrap_or(""));

    if let Some(problem) = &config_problem {
        config_error_row.set_subtitle(problem);
        config_error_row.set_visible(true);
    }

    let (tray_tx, tray_rx) = mpsc::channel::<TrayAction>();
    let tray_handle = match tray::spawn_tray(tray_tx) {
        Ok(handle) => Some(handle),
        Err(error) => {
            eprintln!("odeyoh-settings: panel indicator unavailable: {error}");
            None
        }
    };
    let tray_available = tray_handle.is_some();
    if tray_available {
        hide_to_panel_button.set_visible(true);
        let window_for_hide = window.clone();
        hide_to_panel_button.connect_clicked(move |_| {
            window_for_hide.set_visible(false);
        });
        let window_for_close = window.clone();
        window.connect_close_request(move |_| {
            window_for_close.set_visible(false);
            gtk::glib::Propagation::Stop
        });
    }

    let state = Rc::new(RefCell::new(UiState {
        control,
        socket_error,
        status_row,
        status_icon,
        primary_button: primary_button.clone(),
        cancel_button: cancel_button.clone(),
        model_rows,
        model_store,
        config_path: resolved_config_path,
        language_row,
        engine_row,
        sink_row,
        punctuation_row,
        model_entry,
        device_entry,
        cache_entry,
        toast_overlay,
        last_snapshot: None,
        tray_handle,
        tray_recording: None,
    }));

    // --- Callbacks -------------------------------------------------------
    {
        let state = Rc::clone(&state);
        primary_button.connect_clicked(move |_| {
            let command = {
                let state = state.borrow();
                if state
                    .last_snapshot
                    .as_ref()
                    .is_some_and(StatusSnapshot::is_recording)
                {
                    Command::Stop
                } else {
                    Command::Start
                }
            };
            send_action(&state, command);
        });
    }
    {
        let state = Rc::clone(&state);
        cancel_button.connect_clicked(move |_| {
            send_action(&state, Command::Cancel);
        });
    }
    {
        let state = Rc::clone(&state);
        refresh_button.connect_clicked(move |_| {
            refresh_all(&state);
        });
    }
    {
        let state = Rc::clone(&state);
        apply_button.connect_clicked(move |_| {
            apply_settings(&state);
        });
    }
    {
        let state = Rc::clone(&state);
        gtk::glib::timeout_add_local(Duration::from_millis(500), move || {
            refresh_all(&state);
            gtk::glib::ControlFlow::Continue
        });
    }
    {
        let state = Rc::clone(&state);
        let window_for_tray = window.clone();
        let application = app.clone();
        gtk::glib::timeout_add_local(Duration::from_millis(150), move || {
            while let Ok(action) = tray_rx.try_recv() {
                match action {
                    TrayAction::Show => {
                        window_for_tray.present();
                    }
                    TrayAction::ToggleDictation => {
                        send_action(&state, Command::Toggle);
                    }
                    TrayAction::CancelDictation => {
                        send_action(&state, Command::Cancel);
                    }
                    TrayAction::Quit => {
                        application.quit();
                        break;
                    }
                }
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    refresh_all(&state);
    window.present();
    window
}

fn toggle_command() -> String {
    let binary = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("odeyoh")))
        .filter(|path| path.exists())
        .unwrap_or_else(|| PathBuf::from("odeyoh"));
    format!("{} toggle", binary.display())
}

fn resolve_config(explicit: Option<PathBuf>) -> (Option<PathBuf>, DaemonConfig, Option<String>) {
    let result = match explicit {
        Some(path) => Ok(path),
        None => config::default_env_path().map_err(|error| error.to_string()),
    };
    match result {
        Ok(path) => match DaemonConfig::load(&path) {
            Ok(config) => (Some(path), config, None),
            Err(error) => (Some(path), DaemonConfig::default(), Some(error.to_string())),
        },
        Err(error) => (None, DaemonConfig::default(), Some(error)),
    }
}

fn refresh_all(state: &Rc<RefCell<UiState>>) {
    let snapshot = {
        let mut state = state.borrow_mut();
        match state.control.as_mut() {
            Some(control) => daemon::refresh_status(control),
            None => StatusSnapshot::disconnected(
                state
                    .socket_error
                    .clone()
                    .unwrap_or_else(|| "control socket unavailable".to_owned()),
            ),
        }
    };
    apply_snapshot(state, snapshot);
    refresh_models(state);
}

fn refresh_models(state: &Rc<RefCell<UiState>>) {
    let summaries = {
        let state = state.borrow();
        state.model_store.as_ref().map(models::summaries)
    };
    let Some(summaries) = summaries else {
        return;
    };
    let state = state.borrow();
    for (widgets, summary) in state.model_rows.iter().zip(summaries.iter()) {
        widgets.row.set_title(&summary.title());
        widgets.row.set_subtitle(&summary.detail());
        widgets.status.set_label(summary.status_label());
        widgets.status.remove_css_class("success");
        widgets.status.remove_css_class("dim-label");
        widgets.status.add_css_class(if summary.installed {
            "success"
        } else {
            "dim-label"
        });
    }
}

fn apply_snapshot(state: &Rc<RefCell<UiState>>, snapshot: StatusSnapshot) {
    let recording = snapshot.is_recording();
    let tray_update = {
        let mut state = state.borrow_mut();
        let connected = snapshot.connected && state.control.is_some();
        state.status_icon.set_icon_name(Some(snapshot.icon_name));
        state.status_row.set_title(&snapshot.title);
        state.status_row.set_subtitle(&snapshot.detail);
        state.primary_button.set_label(snapshot.primary_label);
        state.primary_button.set_sensitive(connected);
        state.cancel_button.set_sensitive(connected && recording);
        state.last_snapshot = Some(snapshot);
        if state.tray_recording != Some(recording) {
            state.tray_recording = Some(recording);
            state.tray_handle.clone()
        } else {
            None
        }
    };
    if let Some(handle) = tray_update {
        handle.update(|tray| tray.set_recording(recording));
    }
}

fn send_action(state: &Rc<RefCell<UiState>>, command: Command) {
    let snapshot = {
        let mut state = state.borrow_mut();
        match state.control.as_mut() {
            Some(control) => daemon::run_action(control, command),
            None => StatusSnapshot::disconnected(
                state
                    .socket_error
                    .clone()
                    .unwrap_or_else(|| "control socket unavailable".to_owned()),
            ),
        }
    };
    apply_snapshot(state, snapshot);
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn read_settings(state: &Rc<RefCell<UiState>>) -> Option<(DaemonConfig, PathBuf)> {
    let state = state.borrow();
    let path = state.config_path.clone()?;
    let config = DaemonConfig {
        language: match state.language_row.selected() {
            1 => Language::Spanish,
            _ => Language::English,
        },
        spoken_punctuation: state.punctuation_row.is_active(),
        engine: EngineChoice::ALL
            .get(state.engine_row.selected() as usize)
            .copied()
            .unwrap_or(EngineChoice::Auto),
        model: non_empty(state.model_entry.text().as_str()),
        sink: SinkChoice::ALL
            .get(state.sink_row.selected() as usize)
            .copied()
            .unwrap_or(SinkChoice::Wayland),
        device: non_empty(state.device_entry.text().as_str()),
        model_cache: non_empty(state.cache_entry.text().as_str()),
    };
    Some((config, path))
}

fn apply_settings(state: &Rc<RefCell<UiState>>) {
    let Some((config, path)) = read_settings(state) else {
        toast(state, "Cannot apply settings: config path unavailable");
        return;
    };

    let result = config::apply(&config, &path, &SystemdService);
    let saved = result.is_ok() || matches!(result, Err(config::ConfigError::Service(_)));
    if saved {
        let mut state = state.borrow_mut();
        state.model_store = match config
            .model_cache
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(cache) => Some(ModelStore::new(cache)),
            None => ModelStore::from_env().ok(),
        };
    }
    let message = match result {
        Ok(()) => format!("Saved {} and restarted odeyohd", path.display()),
        Err(error) => format!("Apply failed: {error}"),
    };
    toast(state, &message);
    refresh_all(state);
}

fn toast(state: &Rc<RefCell<UiState>>, message: &str) {
    let state = state.borrow();
    state.toast_overlay.add_toast(adw::Toast::new(message));
}
