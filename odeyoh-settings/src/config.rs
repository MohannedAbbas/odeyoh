use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use odeyoh_core::Language;
use thiserror::Error;

/// Environment variable for the daemon language hint.
pub const LANG_KEY: &str = "ODEYOH_LANG";
/// Environment variable for spoken punctuation.
pub const SPOKEN_PUNCTUATION_KEY: &str = "ODEYOH_SPOKEN_PUNCTUATION";
/// Environment variable for the ASR engine selection.
pub const ENGINE_KEY: &str = "ODEYOH_ENGINE";
/// Environment variable for an explicit model path.
pub const MODEL_KEY: &str = "ODEYOH_MODEL";
/// Environment variable for the text-delivery sink.
pub const SINK_KEY: &str = "ODEYOH_SINK";
/// Environment variable for the capture device id.
pub const DEVICE_KEY: &str = "ODEYOH_DEVICE";
/// Environment variable for the model cache directory.
pub const MODEL_CACHE_KEY: &str = "ODEYOH_MODEL_CACHE";

/// ASR engine choices understood by `odeyohd` through `ODEYOH_ENGINE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineChoice {
    Auto,
    Parakeet,
    Whisper,
}

impl EngineChoice {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Parakeet, Self::Whisper];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Parakeet => "parakeet",
            Self::Whisper => "whisper",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Parakeet => "Parakeet",
            Self::Whisper => "Whisper",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "parakeet" => Some(Self::Parakeet),
            "whisper" => Some(Self::Whisper),
            _ => None,
        }
    }
}

/// Text-delivery sink choices understood by `odeyohd` through `ODEYOH_SINK`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkChoice {
    Wayland,
    Ibus,
    Fcitx,
    Portal,
    Stdout,
}

impl SinkChoice {
    pub const ALL: [Self; 5] = [
        Self::Wayland,
        Self::Ibus,
        Self::Fcitx,
        Self::Portal,
        Self::Stdout,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wayland => "wayland",
            Self::Ibus => "ibus",
            Self::Fcitx => "fcitx",
            Self::Portal => "portal",
            Self::Stdout => "stdout",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Wayland => "Wayland (native)",
            Self::Ibus => "IBus",
            Self::Fcitx => "Fcitx5",
            Self::Portal => "Portal fallback",
            Self::Stdout => "Stdout (debug)",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "wayland" => Some(Self::Wayland),
            "ibus" => Some(Self::Ibus),
            "fcitx" | "fcitx5" => Some(Self::Fcitx),
            "portal" => Some(Self::Portal),
            "stdout" => Some(Self::Stdout),
            _ => None,
        }
    }
}

/// Settings persisted in the systemd `EnvironmentFile` for `odeyohd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaemonConfig {
    pub language: Language,
    pub spoken_punctuation: bool,
    pub engine: EngineChoice,
    pub model: Option<String>,
    pub sink: SinkChoice,
    pub device: Option<String>,
    pub model_cache: Option<String>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            language: Language::English,
            spoken_punctuation: false,
            engine: EngineChoice::Auto,
            model: None,
            sink: SinkChoice::Wayland,
            device: None,
            model_cache: None,
        }
    }
}

/// Errors from loading, saving or applying daemon settings.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to write `{path}`: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("invalid value for {key}: `{value}` (expected {expected})")]
    InvalidValue {
        key: &'static str,
        value: String,
        expected: &'static str,
    },

    #[error("could not determine the config directory: set XDG_CONFIG_HOME or HOME")]
    NoConfigPath,

    #[error("could not restart odeyohd: {0}")]
    Service(String),
}

/// Minimal service control seam so applying settings can be tested without systemd.
pub trait ServiceController {
    fn restart(&self) -> Result<(), String>;
}

/// Restarts the per-user `odeyohd.service` with `systemctl --user`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemdService;

impl ServiceController for SystemdService {
    fn restart(&self) -> Result<(), String> {
        let output = std::process::Command::new("systemctl")
            .args(["--user", "restart", "odeyohd.service"])
            .output()
            .map_err(|error| format!("failed to run systemctl: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            if stderr.is_empty() {
                Err(format!("systemctl exited with {}", output.status))
            } else {
                Err(stderr)
            }
        }
    }
}

/// Resolve `$XDG_CONFIG_HOME/odeyoh/odeyohd.env` (fallback `$HOME/.config/...`).
pub fn default_env_path() -> Result<PathBuf, ConfigError> {
    env_path_from(|key| env::var_os(key)).ok_or(ConfigError::NoConfigPath)
}

/// Testable variant of [`default_env_path`].
pub fn env_path_from(lookup: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(xdg) = lookup("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(xdg).join("odeyoh").join("odeyohd.env"));
    }
    let home = lookup("HOME").filter(|value| !value.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".config")
            .join("odeyoh")
            .join("odeyohd.env"),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EnvLine {
    Raw(String),
    Entry { key: String, value: String },
}

fn is_valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_uppercase() || first == '_')
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn parse_env_value(raw: &str) -> String {
    if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
        let inner = &raw[1..raw.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                if let Some(next) = chars.next() {
                    out.push(next);
                } else {
                    out.push('\\');
                }
            } else {
                out.push(ch);
            }
        }
        out
    } else if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
        raw[1..raw.len() - 1].to_owned()
    } else {
        raw.to_owned()
    }
}

fn format_env_value(value: &str) -> String {
    let simple = !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ':' | '@' | ',')
        });
    if simple {
        return value.to_owned();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn parse_lines(content: &str) -> Vec<EnvLine> {
    content
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return EnvLine::Raw(line.to_owned());
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                return EnvLine::Raw(line.to_owned());
            };
            let key = key.trim();
            if !is_valid_key(key) {
                return EnvLine::Raw(line.to_owned());
            }
            EnvLine::Entry {
                key: key.to_owned(),
                value: parse_env_value(value.trim()),
            }
        })
        .collect()
}

fn set_entry(lines: &mut Vec<EnvLine>, key: &str, value: Option<String>) {
    let indices: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| match line {
            EnvLine::Entry { key: existing, .. } if existing == key => Some(index),
            _ => None,
        })
        .collect();

    match value {
        Some(value) => {
            if let Some(&last) = indices.last() {
                lines[last] = EnvLine::Entry {
                    key: key.to_owned(),
                    value,
                };
                for &index in indices[..indices.len() - 1].iter().rev() {
                    lines.remove(index);
                }
            } else {
                lines.push(EnvLine::Entry {
                    key: key.to_owned(),
                    value,
                });
            }
        }
        None => {
            for &index in indices.iter().rev() {
                lines.remove(index);
            }
        }
    }
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn invalid(key: &'static str, value: &str, expected: &'static str) -> ConfigError {
    ConfigError::InvalidValue {
        key,
        value: value.to_owned(),
        expected,
    }
}

impl DaemonConfig {
    /// Parse the known keys from a systemd `EnvironmentFile`.
    pub fn from_env_content(content: &str) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        for line in parse_lines(content) {
            let EnvLine::Entry { key, value } = line else {
                continue;
            };
            match key.as_str() {
                LANG_KEY => {
                    config.language = Language::parse_code(&value)
                        .map_err(|_| invalid(LANG_KEY, &value, "`en` or `es`"))?;
                }
                SPOKEN_PUNCTUATION_KEY => {
                    config.spoken_punctuation = parse_bool(&value)
                        .ok_or_else(|| invalid(SPOKEN_PUNCTUATION_KEY, &value, "true or false"))?;
                }
                ENGINE_KEY => {
                    config.engine = EngineChoice::parse(&value).ok_or_else(|| {
                        invalid(ENGINE_KEY, &value, "`auto`, `parakeet` or `whisper`")
                    })?;
                }
                MODEL_KEY => {
                    let value = value.trim();
                    config.model = (!value.is_empty()).then(|| value.to_owned());
                }
                SINK_KEY => {
                    config.sink = SinkChoice::parse(&value).ok_or_else(|| {
                        invalid(
                            SINK_KEY,
                            &value,
                            "`wayland`, `ibus`, `fcitx`, `portal` or `stdout`",
                        )
                    })?;
                }
                DEVICE_KEY => {
                    let value = value.trim();
                    config.device = (!value.is_empty()).then(|| value.to_owned());
                }
                MODEL_CACHE_KEY => {
                    let value = value.trim();
                    config.model_cache = (!value.is_empty()).then(|| value.to_owned());
                }
                _ => {}
            }
        }
        Ok(config)
    }

    /// Load settings, returning defaults when the file does not exist yet.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        match fs::read_to_string(path) {
            Ok(content) => Self::from_env_content(&content),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(ConfigError::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    /// Update known keys while preserving comments and unknown entries.
    pub fn render_env_content(&self, existing: &str) -> String {
        let mut lines = parse_lines(existing);
        let optional = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };

        set_entry(&mut lines, LANG_KEY, Some(self.language.code().to_owned()));
        set_entry(
            &mut lines,
            SPOKEN_PUNCTUATION_KEY,
            Some(if self.spoken_punctuation {
                "true".to_owned()
            } else {
                "false".to_owned()
            }),
        );
        set_entry(
            &mut lines,
            ENGINE_KEY,
            Some(self.engine.as_str().to_owned()),
        );
        set_entry(&mut lines, MODEL_KEY, optional(&self.model));
        set_entry(&mut lines, SINK_KEY, Some(self.sink.as_str().to_owned()));
        set_entry(&mut lines, DEVICE_KEY, optional(&self.device));
        set_entry(&mut lines, MODEL_CACHE_KEY, optional(&self.model_cache));

        let mut rendered = String::new();
        for line in lines {
            match line {
                EnvLine::Raw(raw) => {
                    rendered.push_str(&raw);
                }
                EnvLine::Entry { key, value } => {
                    rendered.push_str(&key);
                    rendered.push('=');
                    rendered.push_str(&format_env_value(&value));
                }
            }
            rendered.push('\n');
        }
        rendered
    }

    /// Persist settings to `path`, creating parent directories as needed.
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let existing = match fs::read_to_string(path) {
            Ok(content) => content,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: path.to_path_buf(),
                    source,
                });
            }
        };
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
                path: path.to_path_buf(),
                source,
            })?;
        }
        let rendered = self.render_env_content(&existing);
        fs::write(path, rendered).map_err(|source| ConfigError::Write {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// Save settings and restart `odeyohd` through `service`.
pub fn apply(
    config: &DaemonConfig,
    path: &Path,
    service: &dyn ServiceController,
) -> Result<(), ConfigError> {
    config.save(path)?;
    service.restart().map_err(ConfigError::Service)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn content(lines: &[&str]) -> String {
        let mut text = lines.join("\n");
        text.push('\n');
        text
    }

    #[test]
    fn default_config_is_english_auto_wayland_without_overrides() {
        let config = DaemonConfig::default();
        assert_eq!(config.language, Language::English);
        assert!(!config.spoken_punctuation);
        assert_eq!(config.engine, EngineChoice::Auto);
        assert_eq!(config.sink, SinkChoice::Wayland);
        assert_eq!(config.model, None);
        assert_eq!(config.device, None);
        assert_eq!(config.model_cache, None);
    }

    #[test]
    fn env_path_prefers_xdg_config_home_then_home() {
        let lookup = |key: &str| match key {
            "XDG_CONFIG_HOME" => Some(OsString::from("/xdg")),
            "HOME" => Some(OsString::from("/home/user")),
            _ => None,
        };
        assert_eq!(
            env_path_from(lookup),
            Some(PathBuf::from("/xdg/odeyoh/odeyohd.env"))
        );

        let lookup = |key: &str| match key {
            "HOME" => Some(OsString::from("/home/user")),
            _ => None,
        };
        assert_eq!(
            env_path_from(lookup),
            Some(PathBuf::from("/home/user/.config/odeyoh/odeyohd.env"))
        );

        let lookup = |_: &str| None;
        assert_eq!(env_path_from(lookup), None);
    }

    #[test]
    fn from_env_content_parses_known_keys_and_ignores_unknown_entries() {
        let raw = content(&[
            "# generated settings",
            "ODEYOH_LANG=es",
            "ODEYOH_SPOKEN_PUNCTUATION=true",
            "ODEYOH_ENGINE=whisper",
            "ODEYOH_MODEL=/models/whisper.bin",
            "ODEYOH_SINK=ibus",
            "ODEYOH_DEVICE=alsa_input.usb",
            "ODEYOH_MODEL_CACHE=/tmp/models",
            "UNRELATED=keep",
        ]);
        let config = DaemonConfig::from_env_content(&raw).unwrap();
        assert_eq!(
            config,
            DaemonConfig {
                language: Language::Spanish,
                spoken_punctuation: true,
                engine: EngineChoice::Whisper,
                model: Some("/models/whisper.bin".to_owned()),
                sink: SinkChoice::Ibus,
                device: Some("alsa_input.usb".to_owned()),
                model_cache: Some("/tmp/models".to_owned()),
            }
        );
    }

    #[test]
    fn from_env_content_rejects_invalid_values_and_names_the_key() {
        for (line, key) in [
            ("ODEYOH_LANG=fr", "ODEYOH_LANG"),
            ("ODEYOH_ENGINE=big", "ODEYOH_ENGINE"),
            ("ODEYOH_SINK=carrier", "ODEYOH_SINK"),
            (
                "ODEYOH_SPOKEN_PUNCTUATION=maybe",
                "ODEYOH_SPOKEN_PUNCTUATION",
            ),
        ] {
            let error = DaemonConfig::from_env_content(&content(&[line]))
                .expect_err("invalid value must fail");
            assert!(matches!(error, ConfigError::InvalidValue { .. }), "{error}");
            assert!(error.to_string().contains(key), "{error}");
        }
    }

    #[test]
    fn render_preserves_comments_and_unknown_keys_and_round_trips() {
        let existing = content(&[
            "# my settings",
            "UNKNOWN=keep",
            "ODEYOH_LANG=en",
            "ODEYOH_ENGINE=auto",
            "",
            "# tail comment",
        ]);
        let config = DaemonConfig {
            language: Language::Spanish,
            spoken_punctuation: true,
            engine: EngineChoice::Whisper,
            model: Some("/models/whisper.bin".to_owned()),
            sink: SinkChoice::Ibus,
            device: Some("dev 1".to_owned()),
            model_cache: Some("/cache dir".to_owned()),
        };

        let rendered = config.render_env_content(&existing);
        assert!(rendered.contains("# my settings"), "{rendered}");
        assert!(rendered.contains("UNKNOWN=keep"), "{rendered}");
        assert!(rendered.contains("# tail comment"), "{rendered}");
        assert!(rendered.contains("ODEYOH_LANG=es"), "{rendered}");
        assert!(rendered.contains("ODEYOH_ENGINE=whisper"), "{rendered}");
        assert!(
            rendered.contains("ODEYOH_SPOKEN_PUNCTUATION=true"),
            "{rendered}"
        );
        assert!(
            rendered.contains("ODEYOH_MODEL=/models/whisper.bin"),
            "{rendered}"
        );
        assert!(rendered.contains("ODEYOH_SINK=ibus"), "{rendered}");
        assert!(rendered.contains("ODEYOH_DEVICE=\"dev 1\""), "{rendered}");
        assert!(
            rendered.contains("ODEYOH_MODEL_CACHE=\"/cache dir\""),
            "{rendered}"
        );
        assert!(!rendered.contains("ODEYOH_LANG=en"), "{rendered}");

        let parsed = DaemonConfig::from_env_content(&rendered).unwrap();
        assert_eq!(parsed, config);
        assert!(rendered.ends_with('\n'));
    }

    #[test]
    fn render_removes_cleared_optional_keys_and_deduplicates_known_keys() {
        let existing = content(&[
            "ODEYOH_MODEL=/old",
            "ODEYOH_DEVICE=old",
            "ODEYOH_LANG=en",
            "ODEYOH_LANG=es",
        ]);
        let config = DaemonConfig::default();
        let rendered = config.render_env_content(&existing);

        assert!(!rendered.contains("ODEYOH_MODEL"), "{rendered}");
        assert!(!rendered.contains("ODEYOH_DEVICE"), "{rendered}");
        assert_eq!(rendered.matches("ODEYOH_LANG=").count(), 1, "{rendered}");
        assert!(rendered.contains("ODEYOH_LANG=en"), "{rendered}");
        assert_eq!(rendered, config.render_env_content(&rendered));
    }

    #[test]
    fn load_missing_file_returns_defaults_and_load_reads_existing_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("nested/odeyohd.env");
        assert_eq!(DaemonConfig::load(&path).unwrap(), DaemonConfig::default());

        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "ODEYOH_LANG=es\nODEYOH_SINK=fcitx\n").unwrap();
        let loaded = DaemonConfig::load(&path).unwrap();
        assert_eq!(loaded.language, Language::Spanish);
        assert_eq!(loaded.sink, SinkChoice::Fcitx);
    }

    struct FakeService {
        calls: std::cell::Cell<usize>,
        fail: Option<&'static str>,
    }

    impl ServiceController for FakeService {
        fn restart(&self) -> Result<(), String> {
            self.calls.set(self.calls.get() + 1);
            match self.fail {
                Some(error) => Err(error.to_owned()),
                None => Ok(()),
            }
        }
    }

    #[test]
    fn apply_saves_preserving_existing_entries_and_restarts_the_service() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("odeyoh/odeyohd.env");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "# keep\nCUSTOM=value\nODEYOH_LANG=en\n").unwrap();

        let config = DaemonConfig {
            language: Language::Spanish,
            spoken_punctuation: true,
            ..DaemonConfig::default()
        };
        let service = FakeService {
            calls: std::cell::Cell::new(0),
            fail: None,
        };
        apply(&config, &path, &service).unwrap();

        assert_eq!(service.calls.get(), 1);
        assert_eq!(DaemonConfig::load(&path).unwrap(), config);
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("# keep"), "{raw}");
        assert!(raw.contains("CUSTOM=value"), "{raw}");
    }

    #[test]
    fn apply_reports_service_failure_after_saving() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("odeyohd.env");
        let config = DaemonConfig {
            language: Language::Spanish,
            ..DaemonConfig::default()
        };
        let service = FakeService {
            calls: std::cell::Cell::new(0),
            fail: Some("systemctl not found"),
        };
        let error = apply(&config, &path, &service).expect_err("restart failure must surface");
        assert!(matches!(error, ConfigError::Service(_)), "{error}");
        assert!(error.to_string().contains("systemctl not found"), "{error}");
        assert_eq!(DaemonConfig::load(&path).unwrap(), config);
    }

    #[test]
    fn value_parsers_accept_documented_aliases() {
        assert_eq!(EngineChoice::parse(" AUTO "), Some(EngineChoice::Auto));
        assert_eq!(EngineChoice::parse("Whisper"), Some(EngineChoice::Whisper));
        assert!(EngineChoice::parse("").is_none());
        assert_eq!(SinkChoice::parse("fcitx5"), Some(SinkChoice::Fcitx));
        assert_eq!(SinkChoice::parse("STDOUT"), Some(SinkChoice::Stdout));
        assert!(SinkChoice::parse("none").is_none());
        for engine in EngineChoice::ALL {
            assert_eq!(EngineChoice::parse(engine.as_str()), Some(engine));
        }
        for sink in SinkChoice::ALL {
            assert_eq!(SinkChoice::parse(sink.as_str()), Some(sink));
        }
    }
}
