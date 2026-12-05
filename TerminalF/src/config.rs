use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Shell binary. Empty or missing means `$SHELL`, then `/bin/bash`.
    pub shell: Option<String>,
    pub font_size: f32,
    pub padding: f32,
    pub scrollback: usize,
    pub theme: String,
    pub cursor_style: String,
    pub cursor_blink: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell: None,
            font_size: 14.0,
            padding: 10.0,
            scrollback: 10_000,
            theme: "fern".to_owned(),
            cursor_style: "block".to_owned(),
            cursor_blink: true,
        }
    }
}

impl Config {
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join("terminal-f").join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut config: Self = serde_json::from_str(&raw).unwrap_or_default();
        config.clamp();
        config
    }

    pub fn save(&self) {
        let Some(path) = Self::path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(raw) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, raw);
        }
    }

    pub fn clamp(&mut self) {
        self.font_size = self.font_size.clamp(9.0, 28.0);
        self.padding = self.padding.clamp(0.0, 24.0);
        self.scrollback = self.scrollback.clamp(100, 200_000);
        if !matches!(self.cursor_style.as_str(), "block" | "bar" | "underline") {
            self.cursor_style = "block".to_owned();
        }
    }

    pub fn resolved_shell(&self) -> String {
        self.shell
            .as_ref()
            .map(|shell| shell.trim())
            .filter(|shell| !shell.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                std::env::var("SHELL")
                    .ok()
                    .filter(|shell| !shell.trim().is_empty())
            })
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "powershell.exe".to_owned()
                } else {
                    "/bin/bash".to_owned()
                }
            })
    }
}
