use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_WINDOW_SIZE: u32 = 640;
pub const DEFAULT_TIMEOUT_MS: u64 = 3000;
pub const MIN_WINDOW_SIZE: u32 = 320;
pub const MAX_WINDOW_SIZE: u32 = 2400;
pub const MAX_TIMEOUT_MS: u64 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Dark,
    Light,
    Auto,
}

impl Default for ThemeMode {
    fn default() -> Self {
        ThemeMode::Dark
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Cursor,
    Center,
}

impl Default for Position {
    fn default() -> Self {
        Position::Cursor
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub fn parse(input: &str) -> Result<Self, String> {
        let value = input.trim();
        let hex = value
            .strip_prefix('#')
            .ok_or_else(|| format!("invalid color '{input}': expected #RRGGBB or #RRGGBBAA"))?;
        if hex.len() != 6 && hex.len() != 8 {
            return Err(format!(
                "invalid color '{input}': expected #RRGGBB or #RRGGBBAA"
            ));
        }
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!(
                "invalid color '{input}': expected hexadecimal digits"
            ));
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        Ok(Self {
            r: byte(0),
            g: byte(2),
            b: byte(4),
            a: if hex.len() == 8 { byte(6) } else { 0xff },
        })
    }

    pub fn to_hex(self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            self.r, self.g, self.b, self.a
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Run(String),
    App(String),
    Url(String),
}

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Run(_) => "run",
            Action::App(_) => "app",
            Action::Url(_) => "url",
        }
    }

    pub fn target(&self) -> &str {
        match self {
            Action::Run(s) | Action::App(s) | Action::Url(s) => s,
        }
    }

    pub fn summary(&self) -> String {
        format!("{}: {}", self.kind(), self.target())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: Option<String>,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: Option<String>,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralSettings {
    pub window_size: u32,
    pub timeout_ms: u64,
    pub position: Position,
    pub cursor_command: Option<String>,
    pub theme_mode: ThemeMode,
    pub theme_file: Option<PathBuf>,
    pub shortcut: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSpec {
    pub mode: ThemeMode,
    pub background: Option<String>,
    pub text: Option<String>,
    pub accent: Option<String>,
    pub extra_css: Option<String>,
    pub css_vars: BTreeMap<String, String>,
}

impl ThemeSpec {
    fn base(mode: ThemeMode) -> Self {
        Self {
            mode,
            background: None,
            text: None,
            accent: None,
            extra_css: None,
            css_vars: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub source_path: PathBuf,
    pub config_dir: PathBuf,
    pub general: GeneralSettings,
    pub pages: Vec<Page>,
    pub theme: ThemeSpec,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
}

impl ConfigError {
    pub fn semantic(message: impl Into<String>) -> Self {
        Self {
            line: None,
            column: None,
            message: message.into(),
        }
    }

    pub fn at(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            column: Some(column),
            message: message.into(),
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => write!(f, "line {line}, column {column}: {}", self.message),
            (Some(line), None) => write!(f, "line {line}: {}", self.message),
            _ => write!(f, "{}", self.message),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConfigErrors {
    pub path: PathBuf,
    pub errors: Vec<ConfigError>,
}

impl fmt::Display for ConfigErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}:", self.path.display())?;
        for error in &self.errors {
            writeln!(f, "  {error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigErrors {}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    #[serde(default)]
    general: RawGeneral,
    theme: Option<RawTheme>,
    #[serde(default)]
    page: Vec<RawPage>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGeneral {
    window_size: Option<u32>,
    timeout_ms: Option<u64>,
    position: Option<String>,
    cursor_command: Option<String>,
    theme: Option<String>,
    theme_file: Option<PathBuf>,
    shortcut: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTheme {
    background: Option<String>,
    text: Option<String>,
    accent: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawThemeFile {
    background: Option<String>,
    text: Option<String>,
    accent: Option<String>,
    #[serde(default)]
    css: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPage {
    id: Option<String>,
    label: Option<String>,
    icon: Option<String>,
    description: Option<String>,
    #[serde(default)]
    item: Vec<RawItem>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawItem {
    id: Option<String>,
    label: Option<String>,
    icon: Option<String>,
    description: Option<String>,
    run: Option<String>,
    app: Option<String>,
    url: Option<String>,
}

/// The platform config directory, e.g. ~/.config/rotary/config.toml on Linux.
pub fn default_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rotary")
        .join("config.toml")
}

pub fn expand_tilde(input: &str) -> PathBuf {
    if input == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from("~"));
    }
    if let Some(rest) = input.strip_prefix("~/") {
        return dirs::home_dir()
            .unwrap_or_else(|| PathBuf::from("~"))
            .join(rest);
    }
    PathBuf::from(input)
}

pub fn resolve_config_path(cli: Option<&Path>) -> PathBuf {
    let path = match cli {
        Some(raw) => {
            let expanded = expand_tilde(&raw.to_string_lossy());
            if expanded.is_absolute() {
                expanded
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(expanded)
            }
        }
        None => default_config_path(),
    };
    path
}

pub fn load(path: &Path) -> Result<LoadedConfig, ConfigErrors> {
    let source = fs::read_to_string(path).map_err(|e| ConfigErrors {
        path: path.to_path_buf(),
        errors: vec![ConfigError::semantic(format!("cannot read config: {e}"))],
    })?;
    let base_dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parse_str_with_source(&source, base_dir, path)
}

/// Parse config text. Exposed for tests and `check`.
pub fn parse_str(input: &str, base_dir: &Path) -> Result<LoadedConfig, Vec<ConfigError>> {
    parse_str_inner(input, base_dir, Path::new("<config>"))
}

fn parse_str_with_source(
    input: &str,
    base_dir: &Path,
    source_path: &Path,
) -> Result<LoadedConfig, ConfigErrors> {
    parse_str_inner(input, base_dir, source_path).map_err(|errors| ConfigErrors {
        path: source_path.to_path_buf(),
        errors,
    })
}

fn parse_str_inner(
    input: &str,
    base_dir: &Path,
    source_path: &Path,
) -> Result<LoadedConfig, Vec<ConfigError>> {
    let raw: RawConfig = match toml::from_str(input) {
        Ok(raw) => raw,
        Err(err) => {
            let text = err.to_string();
            let message = text
                .lines()
                .filter(|line| !line.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let error = match err.span() {
                Some(span) => {
                    let (line, column) = line_col(input, span.start);
                    ConfigError::at(line, column, message)
                }
                None => ConfigError::semantic(message),
            };
            return Err(vec![error]);
        }
    };
    validate(raw, base_dir, source_path)
}

fn line_col(input: &str, offset: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut column = 1usize;
    for (index, ch) in input.char_indices() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

fn validate(
    raw: RawConfig,
    base_dir: &Path,
    source_path: &Path,
) -> Result<LoadedConfig, Vec<ConfigError>> {
    let mut errors: Vec<ConfigError> = Vec::new();
    let general_raw = raw.general;

    let window_size = general_raw.window_size.unwrap_or(DEFAULT_WINDOW_SIZE);
    if !(MIN_WINDOW_SIZE..=MAX_WINDOW_SIZE).contains(&window_size) {
        errors.push(ConfigError::semantic(format!(
            "general.window_size must be between {MIN_WINDOW_SIZE} and {MAX_WINDOW_SIZE} (got {window_size})"
        )));
    }

    let timeout_ms = general_raw.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS);
    if timeout_ms > MAX_TIMEOUT_MS {
        errors.push(ConfigError::semantic(format!(
            "general.timeout_ms must be 0..={MAX_TIMEOUT_MS} (got {timeout_ms})"
        )));
    }

    let position = match general_raw.position.as_deref().unwrap_or("cursor") {
        "cursor" => Position::Cursor,
        "center" => Position::Center,
        other => {
            errors.push(ConfigError::semantic(format!(
                "general.position must be \"cursor\" or \"center\" (got \"{other}\")"
            )));
            Position::Cursor
        }
    };

    let theme_mode = match general_raw.theme.as_deref().unwrap_or("dark") {
        "dark" => ThemeMode::Dark,
        "light" => ThemeMode::Light,
        "auto" => ThemeMode::Auto,
        other => {
            errors.push(ConfigError::semantic(format!(
                "general.theme must be \"dark\", \"light\" or \"auto\" (got \"{other}\")"
            )));
            ThemeMode::Dark
        }
    };

    let cursor_command = general_raw
        .cursor_command
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let shortcut = general_raw
        .shortcut
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut theme = ThemeSpec::base(theme_mode);
    if let Some(raw_theme) = &raw.theme {
        apply_theme_colors(
            &mut theme,
            raw_theme.background.as_deref(),
            raw_theme.text.as_deref(),
            raw_theme.accent.as_deref(),
            &mut errors,
        );
    }

    let theme_file = general_raw.theme_file.map(|raw_path| {
        let expanded = expand_tilde(&raw_path.to_string_lossy());
        if expanded.is_absolute() {
            expanded
        } else {
            base_dir.join(expanded)
        }
    });
    let mut extra_css: Option<String> = None;
    let mut theme_css_vars: BTreeMap<String, String> = BTreeMap::new();
    if let Some(path) = &theme_file {
        match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "css" => match fs::read_to_string(path) {
                Ok(css) => extra_css = Some(css),
                Err(e) => errors.push(ConfigError::semantic(format!(
                    "general.theme_file {}: cannot read: {e}",
                    path.display()
                ))),
            },
            "toml" => match fs::read_to_string(path) {
                Ok(text) => match toml::from_str::<RawThemeFile>(&text) {
                    Ok(raw_theme) => {
                        apply_theme_colors(
                            &mut theme,
                            raw_theme.background.as_deref(),
                            raw_theme.text.as_deref(),
                            raw_theme.accent.as_deref(),
                            &mut errors,
                        );
                        theme_css_vars = raw_theme.css;
                    }
                    Err(err) => {
                        let text = err.to_string().replace('\n', " ");
                        errors.push(ConfigError::semantic(format!(
                            "general.theme_file {}: {text}",
                            path.display()
                        )));
                    }
                },
                Err(e) => errors.push(ConfigError::semantic(format!(
                    "general.theme_file {}: cannot read: {e}",
                    path.display()
                ))),
            },
            _ => errors.push(ConfigError::semantic(format!(
                "general.theme_file {}: expected a .toml or .css file",
                path.display()
            ))),
        }
    }
    theme.extra_css = extra_css;
    theme.css_vars = theme_css_vars;

    let mut pages: Vec<Page> = Vec::new();
    let mut page_ids: HashSet<String> = HashSet::new();
    let mut item_ids: HashSet<String> = HashSet::new();

    if raw.page.is_empty() {
        errors.push(ConfigError::semantic(
            "at least one [[page]] must be defined",
        ));
    }

    for (page_index, raw_page) in raw.page.into_iter().enumerate() {
        let page_number = page_index + 1;
        let page_id = match required_field(raw_page.id, "id", &format!("page[{page_number}]"), &mut errors) {
            Some(id) => id,
            None => format!("<page-{page_number}>"),
        };
        if !page_id.starts_with('<') {
            validate_id(&page_id, &format!("page[{page_number}].id"), &mut errors);
            if !page_ids.insert(page_id.clone()) {
                errors.push(ConfigError::semantic(format!(
                    "page[{page_number}]: duplicate page id \"{page_id}\""
                )));
            }
        }
        let page_label = required_field(
            raw_page.label,
            "label",
            &format!("page \"{page_id}\""),
            &mut errors,
        )
        .unwrap_or_else(|| page_id.clone());
        let page_icon = normalize_icon(raw_page.icon);
        let page_description = normalize_optional(raw_page.description);

        if raw_page.item.is_empty() {
            errors.push(ConfigError::semantic(format!(
                "page \"{page_id}\": at least one [[page.item]] is required"
            )));
        }

        let mut items: Vec<Item> = Vec::new();
        for (item_index, raw_item) in raw_page.item.into_iter().enumerate() {
            let item_number = item_index + 1;
            let context = format!("page \"{page_id}\" item[{item_number}]");
            let item_id = match required_field(raw_item.id, "id", &context, &mut errors) {
                Some(id) => id,
                None => format!("<item-{item_number}>"),
            };
            if !item_id.starts_with('<') {
                validate_id(
                    &item_id,
                    &format!("page \"{page_id}\" item[{item_number}].id"),
                    &mut errors,
                );
                if !item_ids.insert(item_id.clone()) {
                    errors.push(ConfigError::semantic(format!(
                        "{context}: duplicate item id \"{item_id}\" (item ids must be globally unique)"
                    )));
                }
            }
            let label = required_field(
                raw_item.label,
                "label",
                &format!("item \"{item_id}\" (page \"{page_id}\")"),
                &mut errors,
            )
            .unwrap_or_else(|| item_id.clone());
            let icon = normalize_icon(raw_item.icon);
            let description = normalize_optional(raw_item.description);

            let mut actions: Vec<(&'static str, String)> = Vec::new();
            if let Some(value) = normalize_action_value(raw_item.run) {
                actions.push(("run", value));
            }
            if let Some(value) = normalize_action_value(raw_item.app) {
                actions.push(("app", value));
            }
            if let Some(value) = normalize_action_value(raw_item.url) {
                actions.push(("url", value));
            }

            let action = if actions.len() != 1 {
                let found = if actions.is_empty() {
                    "none".to_string()
                } else {
                    actions
                        .iter()
                        .map(|(kind, _)| *kind)
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                errors.push(ConfigError::semantic(format!(
                    "{context} (\"{item_id}\"): must have exactly one action (run, app or url); found: {found}"
                )));
                None
            } else {
                let (kind, value) = actions.remove(0);
                match kind {
                    "run" => Some(Action::Run(value)),
                    "app" => Some(Action::App(value)),
                    "url" => {
                        if !is_valid_url(&value) {
                            errors.push(ConfigError::semantic(format!(
                                "{context} (\"{item_id}\").url: invalid URL \"{value}\" (expected a scheme such as https://)"
                            )));
                        }
                        Some(Action::Url(value))
                    }
                    _ => None,
                }
            };

            if let Some(action) = action {
                items.push(Item {
                    id: item_id,
                    label: label.trim().to_string(),
                    icon,
                    description,
                    action,
                });
            }
        }

        pages.push(Page {
            id: page_id,
            label: page_label.trim().to_string(),
            icon: page_icon,
            description: page_description,
            items,
        });
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(LoadedConfig {
        source_path: source_path.to_path_buf(),
        config_dir: base_dir.to_path_buf(),
        general: GeneralSettings {
            window_size,
            timeout_ms,
            position,
            cursor_command,
            theme_mode,
            theme_file,
            shortcut,
        },
        pages,
        theme,
    })
}

fn required_field(
    value: Option<String>,
    field: &str,
    context: &str,
    errors: &mut Vec<ConfigError>,
) -> Option<String> {
    match value {
        Some(value) if !value.trim().is_empty() => Some(value.trim().to_string()),
        _ => {
            errors.push(ConfigError::semantic(format!(
                "{context}: missing required field `{field}`"
            )));
            None
        }
    }
}

fn normalize_action_value(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn normalize_icon(icon: Option<String>) -> String {
    icon.map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "•".to_string())
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn validate_id(id: &str, field: &str, errors: &mut Vec<ConfigError>) {
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        errors.push(ConfigError::semantic(format!(
            "{field}: id \"{id}\" may only contain ASCII letters, digits, '_', '-' and '.'"
        )));
    }
}

fn is_valid_url(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    !rest.is_empty() && !value.chars().any(char::is_whitespace)
}

fn apply_theme_colors(
    theme: &mut ThemeSpec,
    background: Option<&str>,
    text: Option<&str>,
    accent: Option<&str>,
    errors: &mut Vec<ConfigError>,
) {
    for (name, value, slot) in [
        ("background", background, &mut theme.background),
        ("text", text, &mut theme.text),
        ("accent", accent, &mut theme.accent),
    ] {
        if let Some(raw) = value {
            match Rgba::parse(raw) {
                Ok(color) => *slot = Some(color.to_hex()),
                Err(err) => errors.push(ConfigError::semantic(format!("theme.{name}: {err}"))),
            }
        }
    }
}

impl LoadedConfig {
    pub fn find_item(&self, item_id: &str) -> Option<(&Page, &Item)> {
        self.pages
            .iter()
            .find_map(|page| page.items.iter().find(|item| item.id == item_id).map(|item| (page, item)))
    }

    pub fn find_page(&self, page_id: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == page_id)
    }

    pub fn list_text(&self) -> String {
        let mut out = String::new();
        for page in &self.pages {
            out.push_str(&format!("page\t{}\t{}\t{}\n", page.id, page.label, page.icon));
            for item in &page.items {
                out.push_str(&format!(
                    "  item\t{}\t{}\t{}\t{}\n",
                    item.id,
                    item.label,
                    item.icon,
                    item.action.summary()
                ));
            }
        }
        out
    }

    pub fn frontend_pages(&self) -> Vec<FrontendPage> {
        self.pages
            .iter()
            .map(|page| FrontendPage {
                id: page.id.clone(),
                label: page.label.clone(),
                icon: page.icon.clone(),
                description: page.description.clone(),
                items: page
                    .items
                    .iter()
                    .map(|item| FrontendItem {
                        id: item.id.clone(),
                        label: item.label.clone(),
                        icon: item.icon.clone(),
                        description: item.description.clone(),
                        action_kind: item.action.kind(),
                    })
                    .collect(),
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendPage {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: Option<String>,
    pub items: Vec<FrontendItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendItem {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub description: Option<String>,
    pub action_kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrontendPayload {
    pub ok: bool,
    pub pages: Vec<FrontendPage>,
    pub theme: ThemeSpec,
    pub timeout_ms: u64,
    pub hold: bool,
    pub no_anim: bool,
    pub test_mode: bool,
    pub initial_page: Option<String>,
    pub error: Option<String>,
    pub config_path: String,
}

impl FrontendPayload {
    pub fn from_config(
        config: &LoadedConfig,
        hold: bool,
        no_anim: bool,
        test_mode: bool,
        initial_page: Option<String>,
    ) -> Self {
        Self {
            ok: true,
            pages: config.frontend_pages(),
            theme: config.theme.clone(),
            timeout_ms: if hold { 0 } else { config.general.timeout_ms },
            hold,
            no_anim,
            test_mode,
            initial_page,
            error: None,
            config_path: config.source_path.display().to_string(),
        }
    }

    pub fn error(message: impl Into<String>, config_path: impl Into<String>, hold: bool, no_anim: bool, test_mode: bool) -> Self {
        Self {
            ok: false,
            pages: Vec::new(),
            theme: ThemeSpec::base(ThemeMode::Dark),
            timeout_ms: 0,
            hold,
            no_anim,
            test_mode,
            initial_page: None,
            error: Some(message.into()),
            config_path: config_path.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"
[general]
window_size = 640
timeout_ms = 2500
position = "cursor"
theme = "dark"

[theme]
background = "#100c1bc0"
text = "#ebe1ffff"
accent = "#434078ff"

[[page]]
id = "system"
label = "系统"
icon = "⚡"

  [[page.item]]
  id = "sleep"
  label = "立即熄屏"
  icon = "🌙"
  run = "loginctl lock-session"

  [[page.item]]
  id = "calc"
  label = "计算器"
  icon = "🧮"
  app = "gnome-calculator"

  [[page.item]]
  id = "docs"
  label = "文档"
  icon = "🌐"
  url = "https://example.com"
  description = "打开文档"

[[page]]
id = "tools"
label = "工具"
icon = "🧰"

  [[page.item]]
  id = "shot"
  label = "截图"
  icon = "📸"
  run = "grim -g \"$(slurp)\" \"$HOME/Pictures/$(date +%s).png\""
"##;

    fn parse(input: &str) -> Result<LoadedConfig, Vec<ConfigError>> {
        parse_str(input, Path::new("/tmp"))
    }

    #[test]
    fn parses_multiple_pages_and_actions() {
        let cfg = parse(SAMPLE).unwrap();
        assert_eq!(cfg.pages.len(), 2);
        assert_eq!(cfg.pages[0].items.len(), 3);
        assert_eq!(cfg.general.window_size, 640);
        assert_eq!(cfg.general.timeout_ms, 2500);
        assert_eq!(cfg.general.position, Position::Cursor);
        assert_eq!(cfg.general.theme_mode, ThemeMode::Dark);
        assert_eq!(
            cfg.find_item("sleep").unwrap().1.action,
            Action::Run("loginctl lock-session".into())
        );
        assert_eq!(
            cfg.find_item("calc").unwrap().1.action,
            Action::App("gnome-calculator".into())
        );
        assert_eq!(
            cfg.find_item("docs").unwrap().1.action,
            Action::Url("https://example.com".into())
        );
        assert_eq!(
            cfg.theme.background.as_deref(),
            Some("#100c1bc0")
        );
        assert_eq!(cfg.find_item("docs").unwrap().1.description.as_deref(), Some("打开文档"));
    }

    #[test]
    fn applies_defaults() {
        let cfg = parse(
            r#"
[[page]]
id = "main"
label = "Main"
  [[page.item]]
  id = "one"
  label = "One"
  run = "true"
"#,
        )
        .unwrap();
        assert_eq!(cfg.general.window_size, DEFAULT_WINDOW_SIZE);
        assert_eq!(cfg.general.timeout_ms, DEFAULT_TIMEOUT_MS);
        assert_eq!(cfg.general.position, Position::Cursor);
        assert_eq!(cfg.general.theme_mode, ThemeMode::Dark);
        assert_eq!(cfg.pages[0].icon, "•");
    }

    #[test]
    fn rejects_items_with_multiple_actions_and_reports_all() {
        let errors = parse(
            r#"
[[page]]
id = "main"
label = "Main"
  [[page.item]]
  id = "both"
  label = "Both"
  run = "echo hi"
  app = "firefox"
  [[page.item]]
  id = "none"
  label = "None"
"#,
        )
        .unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(errors[0].message.contains("exactly one action"));
        assert!(errors[0].message.contains("run, app"));
        assert!(errors[1].message.contains("found: none"));
    }

    #[test]
    fn rejects_duplicate_ids_and_missing_fields() {
        let errors = parse(
            r#"
[[page]]
id = "a"
label = "A"
  [[page.item]]
  id = "same"
  label = "One"
  run = "true"
[[page]]
id = "a"
icon = "x"
  [[page.item]]
  id = "same"
  label = "Two"
  url = "https://example.com"
"#,
        )
        .unwrap_err();
        let text = errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n");
        assert!(text.contains("missing required field `label`"));
        assert!(text.contains("duplicate page id \"a\""));
        assert!(text.contains("duplicate item id \"same\""));
    }

    #[test]
    fn validates_colors_sizes_urls_and_ids() {
        let errors = parse(
            r##"
[general]
window_size = 10
timeout_ms = 999999999
position = "somewhere"
theme = "neon"

[theme]
background = "#xyz"
text = "#12345"

[[page]]
id = "bad id!"
label = "Bad"
  [[page.item]]
  id = "bad item"
  label = "Bad"
  url = "not a url"
"##,
        )
        .unwrap_err();
        let text = errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n");
        assert!(text.contains("window_size must be between"));
        assert!(text.contains("timeout_ms must be 0"));
        assert!(text.contains("position must be"));
        assert!(text.contains("theme must be"));
        assert!(text.contains("theme.background"));
        assert!(text.contains("theme.text"));
        assert!(text.contains("id \"bad id!\""));
        assert!(text.contains("id \"bad item\""));
        assert!(text.contains("invalid URL"));
    }

    #[test]
    fn syntax_error_has_line_and_column() {
        let errors = parse(
            r#"
[[page]]
id = "main"
label = "Main"
  [[page.item]]
  id = "one"
  label = "One"
  run = "echo
"#,
        )
        .unwrap_err();
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].line, Some(8));
        assert!(errors[0].column.is_some());
        let message = errors[0].to_string();
        assert!(message.starts_with("line 8, column"));
    }

    #[test]
    fn loads_theme_file_relative_to_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("my-theme.toml"),
            r##"
background = "#010203cc"
text = "#fefefeff"
accent = "#11223380"
[css]
radius = "30px"
"##,
        )
        .unwrap();
        let input = r##"
[general]
theme = "light"
theme_file = "my-theme.toml"
[[page]]
id = "main"
label = "Main"
  [[page.item]]
  id = "one"
  label = "One"
  run = "true"
"##;
        let cfg = parse_str(input, dir.path()).unwrap();
        assert_eq!(cfg.theme.background.as_deref(), Some("#010203cc"));
        assert_eq!(cfg.theme.text.as_deref(), Some("#fefefeff"));
        assert_eq!(cfg.theme.accent.as_deref(), Some("#11223380"));
        assert_eq!(cfg.theme.css_vars.get("radius").map(String::as_str), Some("30px"));
    }

    #[test]
    fn loads_css_theme_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("t.css"), ":root { --rotary-accent: red; }").unwrap();
        let input = r##"
[general]
theme_file = "t.css"
[[page]]
id = "main"
label = "Main"
  [[page.item]]
  id = "one"
  label = "One"
  run = "true"
"##;
        let cfg = parse_str(input, dir.path()).unwrap();
        assert_eq!(
            cfg.theme.extra_css.as_deref(),
            Some(":root { --rotary-accent: red; }")
        );
    }

    #[test]
    fn list_text_contains_ids_labels_and_actions() {
        let cfg = parse(SAMPLE).unwrap();
        let text = cfg.list_text();
        assert!(text.contains("page\tsystem\t系统\t⚡"));
        assert!(text.contains("item\tsleep\t立即熄屏\t🌙\trun: loginctl lock-session"));
        assert!(text.contains("item\tcalc\t计算器\t🧮\tapp: gnome-calculator"));
        assert!(text.contains("item\tdocs\t文档\t🌐\turl: https://example.com"));
    }

    #[test]
    fn frontend_payload_omits_action_targets_but_keeps_kind() {
        let cfg = parse(SAMPLE).unwrap();
        let payload = FrontendPayload::from_config(&cfg, false, false, false, None);
        let json = serde_json::to_string(&payload).unwrap();
        assert!(json.contains("\"actionKind\":\"run\""));
        assert!(!json.contains("loginctl lock-session"));
        assert_eq!(payload.timeout_ms, 2500);
        let hold = FrontendPayload::from_config(&cfg, true, false, false, None);
        assert_eq!(hold.timeout_ms, 0);
    }

    #[test]
    fn empty_page_is_rejected() {
        let errors = parse(
            r#"
[[page]]
id = "empty"
label = "Empty"
"#,
        )
        .unwrap_err();
        assert!(errors[0].message.contains("at least one [[page.item]]"));
    }

    #[test]
    fn parse_cursor_output_handles_json_and_pair() {
        let pos = crate::config::parse_cursor_output(
            r#"{"x":1169.42,"y":301.10,"monitor":"eDP-1"}"#,
        )
        .unwrap();
        assert!((pos.x - 1169.42).abs() < 1e-6);
        assert!((pos.y - 301.10).abs() < 1e-6);
        assert_eq!(pos.monitor.as_deref(), Some("eDP-1"));

        let pos = parse_cursor_output(" 12.5 , 34 ").unwrap();
        assert_eq!(pos.x, 12.5);
        assert_eq!(pos.y, 34.0);
        assert!(parse_cursor_output("nonsense").is_err());
    }
}

/// A cursor position in the same logical coordinate space used by monitors.
#[derive(Debug, Clone, PartialEq)]
pub struct CursorPoint {
    pub x: f64,
    pub y: f64,
    pub monitor: Option<String>,
}

/// Parse the output of `general.cursor_command`.
/// Accepts JSON `{"x":..,"y":..,"monitor":"..."}` or `"x,y"`.
pub fn parse_cursor_output(input: &str) -> Result<CursorPoint, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("empty cursor command output".into());
    }
    if trimmed.starts_with('{') {
        let value: serde_json::Value =
            serde_json::from_str(trimmed).map_err(|e| format!("invalid cursor JSON: {e}"))?;
        let x = json_number(value.get("x"), "x")?;
        let y = json_number(value.get("y"), "y")?;
        let monitor = value
            .get("monitor")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        return Ok(CursorPoint { x, y, monitor });
    }
    let mut parts = trimmed.split(',');
    let x = parts
        .next()
        .ok_or_else(|| "missing x in cursor command output".to_string())?
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("invalid x in cursor command output: '{trimmed}'"))?;
    let y = parts
        .next()
        .ok_or_else(|| "missing y in cursor command output".to_string())?
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("invalid y in cursor command output: '{trimmed}'"))?;
    if parts.next().is_some() {
        return Err(format!("unexpected extra fields in cursor command output: '{trimmed}'"));
    }
    Ok(CursorPoint { x, y, monitor: None })
}

fn json_number(value: Option<&serde_json::Value>, name: &str) -> Result<f64, String> {
    let value = value.ok_or_else(|| format!("missing '{name}' in cursor JSON"))?;
    if let Some(number) = value.as_f64() {
        return Ok(number);
    }
    if let Some(text) = value.as_str() {
        return text
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("'{name}' is not a number in cursor JSON"));
    }
    Err(format!("'{name}' is not a number in cursor JSON"))
}
