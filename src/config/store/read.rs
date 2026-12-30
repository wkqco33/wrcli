//! Config file discovery, reading, merging, and serde deserialization.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::super::parser::parse_config_content;
#[cfg(feature = "serde")]
use super::super::settings::build_settings;
use super::super::value::ConfigValue;
use super::{Config, expand_path, supported_extensions};
use crate::error::{Result, WrCliError};

impl Config {
    // ── File settings ─────────────────────────────────────────────────────────

    /// Base config file name without extension (e.g. `"config"`, `"myapp"`).
    pub fn set_config_name(mut self, name: &str) -> Self {
        self.config_name = Some(name.to_owned());
        self
    }

    /// Config file format: `"toml"`, `"json"`, `"yaml"` / `"yml"`.
    pub fn set_config_type(mut self, t: &str) -> Self {
        self.config_type = Some(t.to_ascii_lowercase());
        self
    }

    /// Adds a directory to search for config files. Supports `~` and `$VAR` expansion.
    pub fn add_config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_paths.push(path.into());
        self
    }

    /// Explicitly sets a single config file path. Supports `~` and `$VAR` expansion.
    ///
    /// Loads directly from this path regardless of config name/type/search paths.
    /// The format is inferred automatically from the extension (`.toml`/`.json`/`.yaml`/`.yml`).
    pub fn set_config_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_file = Some(path.into());
        self
    }

    /// Loads the config file from the first matching path.
    ///
    /// Returns [`WrCliError::ConfigFileNotFound`] if no file is found.
    /// Use `.read_in_config().ok()` to ignore a missing file.
    pub fn read_in_config(&mut self) -> Result<()> {
        if let Some(file) = self.config_file.clone() {
            return self.read_explicit_file(file);
        }
        let name = self
            .config_name
            .as_deref()
            .ok_or_else(|| WrCliError::ConfigFileNotFound {
                name: "<not set>".to_owned(),
                paths: vec![],
            })?;

        // If no format was specified, try every supported extension candidate in order.
        let extensions: Vec<String> = match self.config_type.as_deref() {
            Some(t) => vec![t.to_owned()],
            None => supported_extensions(),
        };
        let paths = self.search_paths();

        for ext in &extensions {
            let filename = format!("{}.{}", name, ext);
            for path in &paths {
                let expanded = expand_path(path);
                let full = expanded.join(&filename);
                log::debug!("searching for config file: {}", full.display());
                if full.exists() {
                    log::debug!("found config file: {}", full.display());
                    let content =
                        std::fs::read_to_string(&full).map_err(|e| WrCliError::FileIo {
                            path: full.display().to_string(),
                            source: e,
                        })?;
                    self.file_values =
                        parse_config_content(&content, ext, &full.display().to_string())?;
                    self.loaded_file = Some(full);
                    return Ok(());
                }
            }
        }

        Err(WrCliError::ConfigFileNotFound {
            name: format!("{}.{}", name, extensions.join("|")),
            paths: paths.iter().map(|p| p.display().to_string()).collect(),
        })
    }

    fn read_explicit_file(&mut self, file: PathBuf) -> Result<()> {
        let expanded = expand_path(&file);
        let ext = expanded
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default();
        let content = std::fs::read_to_string(&expanded).map_err(|e| WrCliError::FileIo {
            path: expanded.display().to_string(),
            source: e,
        })?;
        self.file_values = parse_config_content(&content, &ext, &expanded.display().to_string())?;
        self.loaded_file = Some(expanded);
        Ok(())
    }

    /// List of user-added search paths plus the standard locations appended.
    ///
    /// Viper style: user paths -> `$XDG_CONFIG_HOME/<name>` or `~/.config/<name>`
    /// -> `~/.<name>` -> current directory.
    fn search_paths(&self) -> Vec<PathBuf> {
        let mut paths = self.config_paths.clone();
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from));
        if let Some(name) = &self.config_name
            && let Some(home) = &home
        {
            let xdg = std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            paths.push(xdg.join(name));
            paths.push(home.join(format!(".{}", name)));
        }
        paths.push(PathBuf::from("."));
        paths
    }

    // ── Reading & merging ─────────────────────────────────────────────────────

    /// Reads from a reader and replaces the file layer (Viper's `ReadConfig`).
    ///
    /// The format must be set via [`Config::set_config_type`].
    pub fn read_config<R: Read>(&mut self, mut reader: R) -> Result<()> {
        let ext = self
            .config_type
            .clone()
            .ok_or(WrCliError::ConfigTypeNotSet)?;
        let mut content = String::new();
        reader.read_to_string(&mut content)?;
        self.file_values = parse_config_content(&content, &ext, "<reader>")?;
        self.loaded_file = None;
        Ok(())
    }

    /// Merges a config file into the existing file layer (Viper's `MergeInConfig`).
    ///
    /// Keys that already exist are kept.
    pub fn merge_in_config(&mut self, path: impl AsRef<Path>) -> Result<()> {
        let expanded = expand_path(path.as_ref());
        let ext = expanded
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .ok_or_else(|| WrCliError::UnsupportedConfigFormat(String::new()))?;
        let content = std::fs::read_to_string(&expanded).map_err(|e| WrCliError::FileIo {
            path: expanded.display().to_string(),
            source: e,
        })?;
        let merged = parse_config_content(&content, &ext, &expanded.display().to_string())?;
        self.merge_values(merged);
        Ok(())
    }

    /// Merges a key-value map into the existing file layer (Viper's `MergeConfigMap`).
    ///
    /// Keys that already exist are kept.
    pub fn merge_config_map(&mut self, map: impl IntoIterator<Item = (String, ConfigValue)>) {
        let merged: HashMap<String, ConfigValue> = map
            .into_iter()
            .map(|(k, v)| (self.canonical_key(&k), v))
            .collect();
        self.merge_values(merged);
    }

    fn merge_values(&mut self, merged: HashMap<String, ConfigValue>) {
        for (k, v) in merged {
            self.file_values.entry(k).or_insert(v);
        }
    }

    // ── Deserialization (serde) ───────────────────────────────────────────────

    /// Deserializes the settings merged from all layers into `T` (Viper's `Unmarshal`).
    #[cfg(feature = "serde")]
    pub fn unmarshal<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        let settings = self.all_settings();
        T::deserialize(super::super::de::ConfigDeserializer::map(&settings))
    }

    /// Deserializes the settings under `key` into `T` (Viper's `UnmarshalKey`).
    #[cfg(feature = "serde")]
    pub fn unmarshal_key<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<T> {
        if let Some(value) = self.get(key) {
            return T::deserialize(super::super::de::ConfigDeserializer::value(&value));
        }
        let settings = build_settings(self.subtree(key));
        if settings.is_empty() {
            return Err(WrCliError::ConfigDeserializeError(format!(
                "key '{}' not found",
                key
            )));
        }
        T::deserialize(super::super::de::ConfigDeserializer::map(&settings))
    }
}
