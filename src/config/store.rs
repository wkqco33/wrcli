use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use super::value::ConfigValue;

mod read;
mod subtree;
mod watch;
mod write;

pub use watch::ConfigWatcher;

/// Config store inspired by Go's Viper.
///
/// Reads four sources in ascending priority order:
/// 1. Programmatic defaults ([`Config::set_default`])
/// 2. Config file ([`Config::read_in_config`])
/// 3. Environment variables ([`Config::automatic_env`], [`Config::bind_env`])
/// 4. CLI flag overrides (injected automatically after flag parsing)
///
/// Supports dot-notation keys for nested access: `"database.host"`.
///
/// # Supported formats
///
/// | Format | Feature flag    |
/// |------|-----------------|
/// | TOML | `toml-config`   |
/// | JSON | `json-config`   |
/// | YAML | `yaml-config`   |
///
/// # Example
/// ```no_run
/// use wrcli::Config;
///
/// let mut cfg = Config::new()
///     .set_config_name("myapp")
///     .set_config_type("toml")
///     .add_config_path(".")
///     .set_default("server.port", 8080i64)
///     .automatic_env()
///     .set_env_prefix("MYAPP");
///
/// cfg.read_in_config().ok();
/// let port = cfg.get_int("server.port").unwrap_or(8080);
/// ```
#[derive(Debug, Clone)]
pub struct Config {
    // Priority layer 1 (lowest): programmatic defaults
    defaults: HashMap<String, ConfigValue>,
    // Priority layer 2: config file values
    file_values: HashMap<String, ConfigValue>,
    // Priority layer 3: CLI flag overrides
    flag_values: HashMap<String, ConfigValue>,
    // Priority layer 4 (highest): explicit values set via `set()`
    explicit_values: HashMap<String, ConfigValue>,
    // alias -> canonical key
    aliases: HashMap<String, String>,

    config_name: Option<String>,
    config_type: Option<String>,
    config_paths: Vec<PathBuf>,
    config_file: Option<PathBuf>,
    loaded_file: Option<PathBuf>,

    env_prefix: Option<String>,
    env_prefix_upper: Option<String>,
    auto_env: bool,
    allow_empty_env: bool,
    env_key_replacer: Option<Vec<(String, String)>>,
    explicit_env_bindings: HashMap<String, String>,

    key_delim: char,

    on_change: Option<ChangeCallback>,
    watch_interval: Duration,
}

/// Config change callback (shared with the watcher thread).
#[derive(Clone)]
struct ChangeCallback(Arc<dyn Fn(&Config) + Send + Sync>);

impl ChangeCallback {
    pub(super) fn call(&self, config: &Config) {
        (self.0)(config)
    }
}

impl std::fmt::Debug for ChangeCallback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChangeCallback")
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            defaults: HashMap::new(),
            file_values: HashMap::new(),
            flag_values: HashMap::new(),
            explicit_values: HashMap::new(),
            aliases: HashMap::new(),
            config_name: None,
            config_type: None,
            config_paths: Vec::new(),
            config_file: None,
            loaded_file: None,
            env_prefix: None,
            env_prefix_upper: None,
            auto_env: false,
            allow_empty_env: true,
            env_key_replacer: None,
            explicit_env_bindings: HashMap::new(),
            key_delim: '.',
            on_change: None,
            watch_interval: Duration::from_secs(1),
        }
    }
}

/// The layer where [`Config::resolve`] found the value.
enum Layer<'a> {
    Explicit(&'a ConfigValue),
    Flag(&'a ConfigValue),
    Env(String),
    File(&'a ConfigValue),
    Default(&'a ConfigValue),
}

impl Config {
    pub fn new() -> Self {
        Default::default()
    }

    // ── Defaults ─────────────────────────────────────────────────────────────

    /// Sets a programmatic default (lowest priority).
    pub fn set_default(mut self, key: &str, val: impl Into<ConfigValue>) -> Self {
        let key = self.canonical_key(key);
        self.defaults.insert(key, val.into());
        self
    }

    /// Sets an explicit value (highest priority, Viper's `Set`).
    pub fn set(mut self, key: &str, val: impl Into<ConfigValue>) -> Self {
        let key = self.canonical_key(key);
        self.explicit_values.insert(key, val.into());
        self
    }

    /// Registers `key`'s value to be returned when looked up via `alias` (Viper's `RegisterAlias`).
    pub fn register_alias(mut self, alias: &str, key: &str) -> Self {
        let alias = self.canonical_key(alias);
        let key = self.canonical_key(key);
        self.aliases.insert(alias, key);
        self
    }

    /// Changes the nested key delimiter (default `'.'`, Viper's `SetKeyDelimiter`).
    pub fn set_key_delimiter(mut self, delim: char) -> Self {
        self.key_delim = delim;
        self
    }

    /// Sets the replacement pairs applied when generating env variable names (Viper's `SetEnvKeyReplacer`).
    ///
    /// Applied in order to the uppercased key. Defaults to `.`/`-` -> `_`.
    pub fn set_env_key_replacer(mut self, pairs: &[(&str, &str)]) -> Self {
        self.env_key_replacer = Some(
            pairs
                .iter()
                .map(|(from, to)| ((*from).to_owned(), (*to).to_owned()))
                .collect(),
        );
        self
    }

    /// Sets whether empty env variables count as values (Viper's `AllowEmptyEnv`).
    ///
    /// Defaults to `true` (empty values are used). Viper's default behavior (empty = unset) is `false`.
    pub fn allow_empty_env(mut self, allow: bool) -> Self {
        self.allow_empty_env = allow;
        self
    }

    // ── Environment variables ────────────────────────────────────────────────

    /// Automatically looks up an env variable for every key queried.
    ///
    /// The env variable name is derived from the key: uppercase + `.` -> `_`.
    /// With a prefix set: `PREFIX_KEY_SUBKEY`.
    pub fn automatic_env(mut self) -> Self {
        self.auto_env = true;
        self
    }

    /// Adds a prefix to automatic env variable lookup (e.g. `"MYAPP"`).
    pub fn set_env_prefix(mut self, prefix: &str) -> Self {
        self.env_prefix_upper = Some(prefix.to_uppercase());
        self.env_prefix = Some(prefix.to_owned());
        self
    }

    /// Explicitly binds a config key to a specific env variable.
    pub fn bind_env(mut self, key: &str, env_var: &str) -> Self {
        let key = self.canonical_key(key);
        self.explicit_env_bindings.insert(key, env_var.to_owned());
        self
    }

    // ── Internal: flag binding ────────────────────────────────────────────────

    /// Injects a CLI flag value into the highest-priority layer.
    ///
    /// Called automatically by the command execution engine for flags the user actually passed.
    pub(crate) fn bind_flag_value(&mut self, key: &str, val: ConfigValue) {
        let key = self.canonical_key(key);
        self.flag_values.insert(key, val);
    }

    // ── Getter ───────────────────────────────────────────────────────────────

    /// Internal (dot-notation) key reflecting aliases and the custom delimiter.
    fn canonical_key(&self, key: &str) -> String {
        let mut key = if self.key_delim == '.' {
            key.to_owned()
        } else {
            key.replace(self.key_delim, ".")
        };
        let mut hops = 0;
        while let Some(target) = self.aliases.get(&key) {
            key = target.clone();
            hops += 1;
            if hops >= 32 {
                log::warn!("alias cycle detected near '{}'", key);
                break;
            }
        }
        key
    }

    /// Finds `key` in the priority layers and returns it. Only env is looked up dynamically, so it holds an owned string.
    fn resolve(&self, key: &str) -> Option<Layer<'_>> {
        let key = self.canonical_key(key);
        if let Some(v) = self.explicit_values.get(&key) {
            return Some(Layer::Explicit(v));
        }
        if let Some(v) = self.flag_values.get(&key) {
            return Some(Layer::Flag(v));
        }
        if let Some(v) = self.env_lookup(&key) {
            return Some(Layer::Env(v));
        }
        if let Some(v) = self.file_values.get(&key) {
            return Some(Layer::File(v));
        }
        self.defaults.get(&key).map(Layer::Default)
    }

    /// `true` if any layer has a value (including defaults, same as Viper).
    pub fn is_set(&self, key: &str) -> bool {
        self.resolve(key).is_some()
    }

    /// Raw [`ConfigValue`] lookup. Priority: Set > CLI flags > environment > config file > defaults.
    ///
    /// Environment variables are always strings, so they are returned wrapped in [`ConfigValue::String`].
    pub fn get(&self, key: &str) -> Option<ConfigValue> {
        match self.resolve(key)? {
            Layer::Env(v) => Some(ConfigValue::String(v)),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                Some(v.clone())
            }
        }
    }

    /// Looks up the [`ConfigValue`] reference from the stored layers (Set/flags/file/defaults).
    /// The environment layer is a dynamic lookup, so it is not included.
    pub fn get_ref(&self, key: &str) -> Option<&ConfigValue> {
        let key = self.canonical_key(key);
        self.explicit_values
            .get(&key)
            .or_else(|| self.flag_values.get(&key))
            .or_else(|| self.file_values.get(&key))
            .or_else(|| self.defaults.get(&key))
    }

    /// Looks up the value as `String` (number/bool values are coerced to strings).
    pub fn get_string(&self, key: &str) -> Option<String> {
        match self.resolve(key)? {
            Layer::Env(v) => Some(v),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_string_coerce()
            }
        }
    }

    /// Looks up the value as `i64` (parses a string if needed).
    pub fn get_int(&self, key: &str) -> Option<i64> {
        match self.resolve(key)? {
            Layer::Env(v) => v.trim().parse().ok(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_int_coerce()
            }
        }
    }

    /// Looks up the value as `i64`. Same as [`Config::get_int`] (Viper naming compatibility).
    pub fn get_int64(&self, key: &str) -> Option<i64> {
        self.get_int(key)
    }

    /// Looks up the value as `u64` (negative values are `None`).
    pub fn get_uint(&self, key: &str) -> Option<u64> {
        match self.resolve(key)? {
            Layer::Env(v) => v.trim().parse().ok(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_uint_coerce()
            }
        }
    }

    /// Looks up the value as `bool` (`true/false/1/0/yes/no` accepted).
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.resolve(key)? {
            Layer::Env(v) => crate::config::ConfigValue::String(v).to_bool_coerce(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_bool_coerce()
            }
        }
    }

    /// Looks up the value as `f64` (parses a string if needed).
    pub fn get_float(&self, key: &str) -> Option<f64> {
        match self.resolve(key)? {
            Layer::Env(v) => v.trim().parse().ok(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_float_coerce()
            }
        }
    }

    /// Looks up the value as `Vec<String>`. Environment variables are split on commas (`,`) into an array.
    pub fn get_string_vec(&self, key: &str) -> Option<Vec<String>> {
        match self.resolve(key)? {
            Layer::Env(v) => Some(
                v.split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect(),
            ),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => match v {
                ConfigValue::String(s) => Some(
                    s.split(',')
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty())
                        .collect(),
                ),
                other => other
                    .as_array()
                    .map(|arr| arr.iter().filter_map(|v| v.to_string_coerce()).collect()),
            },
        }
    }

    /// Looks up the value as `Vec<String>`. Same as [`Config::get_string_vec`] (Viper naming compatibility).
    pub fn get_string_slice(&self, key: &str) -> Option<Vec<String>> {
        self.get_string_vec(key)
    }

    /// Looks up the value as [`std::time::Duration`].
    ///
    /// Strings are parsed Go-style (`"1h30m"`, `"250ms"`); numbers are interpreted as seconds.
    pub fn get_duration(&self, key: &str) -> Option<Duration> {
        match self.resolve(key)? {
            Layer::Env(v) => ConfigValue::String(v).to_duration_coerce(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_duration_coerce()
            }
        }
    }

    /// Looks up the value as [`std::time::SystemTime`].
    ///
    /// Numbers are interpreted as Unix epoch seconds; strings as RFC3339 or Unix seconds.
    pub fn get_time(&self, key: &str) -> Option<SystemTime> {
        match self.resolve(key)? {
            Layer::Env(v) => ConfigValue::String(v).to_time_coerce(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_time_coerce()
            }
        }
    }

    /// Looks up the value as a byte count (`u64`). Supports 1024-based units such as `"1KB"`, `"1.5MB"`, `"2GiB"`.
    pub fn get_size_in_bytes(&self, key: &str) -> Option<u64> {
        match self.resolve(key)? {
            Layer::Env(v) => ConfigValue::String(v).to_size_in_bytes_coerce(),
            Layer::Explicit(v) | Layer::Flag(v) | Layer::File(v) | Layer::Default(v) => {
                v.to_size_in_bytes_coerce()
            }
        }
    }

    // ── Internal helpers ──────────────────────────────────────────────────────

    fn env_lookup(&self, key: &str) -> Option<String> {
        if let Some(env_var) = self.explicit_env_bindings.get(key)
            && let Some(v) = read_env(env_var, self.allow_empty_env)
        {
            return Some(v);
        }
        if self.auto_env
            && let Some(v) = read_env(&self.key_to_env_var(key), self.allow_empty_env)
        {
            return Some(v);
        }
        None
    }

    fn key_to_env_var(&self, key: &str) -> String {
        let upper = match &self.env_prefix_upper {
            Some(prefix) => format!("{}_{}", prefix, key).to_uppercase(),
            None => key.to_uppercase(),
        };
        match &self.env_key_replacer {
            Some(pairs) => pairs.iter().fold(upper, |acc, (from, to)| {
                acc.replace(from.as_str(), to.as_str())
            }),
            None => upper.replace(['.', '-'], "_"),
        }
    }
}

/// Env variable lookup. If `allow_empty` is false, an empty value is treated as unset.
fn read_env(var: &str, allow_empty: bool) -> Option<String> {
    match std::env::var(var) {
        Ok(v) if allow_empty || !v.is_empty() => Some(v),
        _ => None,
    }
}

/// List of supported config extensions based on enabled features.
fn supported_extensions() -> Vec<String> {
    #[allow(unused_mut)]
    let mut exts = Vec::new();
    #[cfg(feature = "toml-config")]
    exts.push("toml".to_owned());
    #[cfg(feature = "json-config")]
    exts.push("json".to_owned());
    #[cfg(feature = "yaml-config")]
    {
        exts.push("yaml".to_owned());
        exts.push("yml".to_owned());
    }
    #[cfg(feature = "dotenv-config")]
    {
        exts.push("env".to_owned());
        exts.push("dotenv".to_owned());
    }
    #[cfg(feature = "properties-config")]
    {
        exts.push("properties".to_owned());
        exts.push("props".to_owned());
        exts.push("prop".to_owned());
    }
    #[cfg(feature = "ini-config")]
    exts.push("ini".to_owned());
    exts
}

pub(super) fn expand_path(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    match shellexpand::full(&s) {
        Ok(expanded) => PathBuf::from(expanded.as_ref()),
        Err(e) => {
            log::warn!("failed to expand path '{}': {}", s, e);
            path.to_path_buf()
        }
    }
}
