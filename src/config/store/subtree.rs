//! Key enumeration and subtree helpers.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::super::settings::{SettingsMap, build_settings};
use super::super::value::ConfigValue;
use super::Config;

impl Config {
    // ── Enumeration & subtrees ────────────────────────────────────────────────

    /// Returns the keys from all layers, sorted (Viper's `AllKeys`).
    pub fn all_keys(&self) -> Vec<String> {
        let mut keys: BTreeSet<String> = BTreeSet::new();
        keys.extend(self.defaults.keys().cloned());
        keys.extend(self.file_values.keys().cloned());
        keys.extend(self.flag_values.keys().cloned());
        keys.extend(self.explicit_values.keys().cloned());
        keys.extend(self.explicit_env_bindings.keys().cloned());
        keys.into_iter().collect()
    }

    /// Nested settings tree merging all layers (Viper's `AllSettings`).
    ///
    /// The automatic env layer is not included because its keys cannot be enumerated.
    pub fn all_settings(&self) -> SettingsMap {
        build_settings(
            self.all_keys()
                .into_iter()
                .filter_map(|k| self.get(&k).map(|v| (k, v))),
        )
    }

    /// Relative key -> value list directly under `key` (subtree).
    pub(super) fn subtree(&self, key: &str) -> Vec<(String, ConfigValue)> {
        let prefix = format!("{}.", self.canonical_key(key));
        self.all_keys()
            .into_iter()
            .filter_map(|k| {
                k.strip_prefix(&prefix)
                    .and_then(|rest| self.get(&k).map(|v| (rest.to_owned(), v)))
            })
            .collect()
    }

    /// Returns the values under `key` as a nested tree (Viper's `GetStringMap`).
    pub fn get_string_map(&self, key: &str) -> Option<SettingsMap> {
        let entries = self.subtree(key);
        (!entries.is_empty()).then(|| build_settings(entries))
    }

    /// Returns the values under `key` as a `String` map (Viper's `GetStringMapString`).
    pub fn get_string_map_string(&self, key: &str) -> Option<BTreeMap<String, String>> {
        let entries = self.subtree(key);
        if entries.is_empty() {
            return None;
        }
        Some(
            entries
                .into_iter()
                .filter_map(|(k, v)| v.to_string_coerce().map(|s| (k, s)))
                .collect(),
        )
    }

    /// Returns the array values under `key` as a `Vec<String>` map (Viper's `GetStringMapStringSlice`).
    pub fn get_string_map_string_slice(&self, key: &str) -> Option<BTreeMap<String, Vec<String>>> {
        let entries = self.subtree(key);
        if entries.is_empty() {
            return None;
        }
        Some(
            entries
                .into_iter()
                .filter_map(|(k, v)| {
                    v.as_array()
                        .map(|arr| (k, arr.iter().filter_map(|x| x.to_string_coerce()).collect()))
                })
                .collect(),
        )
    }

    /// Returns a new `Config` containing only the subtree under `key` (Viper's `Sub`).
    ///
    /// Copies the stored layers and env settings. Automatic env lookup is relative to the key,
    /// so the env variable names may differ from the original.
    pub fn sub(&self, key: &str) -> Config {
        let prefix = format!("{}.", self.canonical_key(key));
        let strip = |k: &str| k.strip_prefix(&prefix).map(str::to_owned);
        let collect = |layer: &HashMap<String, ConfigValue>| {
            layer
                .iter()
                .filter_map(|(k, v)| strip(k).map(|k| (k, v.clone())))
                .collect::<HashMap<_, _>>()
        };
        let aliases = self
            .aliases
            .iter()
            .filter_map(|(alias, target)| {
                let stripped = strip(target)?;
                if stripped == *alias {
                    None
                } else {
                    Some((alias.clone(), stripped))
                }
            })
            .collect();
        Config {
            auto_env: self.auto_env,
            allow_empty_env: self.allow_empty_env,
            env_prefix: self.env_prefix.clone(),
            env_prefix_upper: self.env_prefix_upper.clone(),
            env_key_replacer: self.env_key_replacer.clone(),
            key_delim: self.key_delim,
            defaults: collect(&self.defaults),
            file_values: collect(&self.file_values),
            flag_values: collect(&self.flag_values),
            explicit_values: collect(&self.explicit_values),
            explicit_env_bindings: self
                .explicit_env_bindings
                .iter()
                .filter_map(|(k, v)| strip(k).map(|k| (k, v.clone())))
                .collect(),
            aliases,
            ..Config::default()
        }
    }
}
