#[cfg(any(
    feature = "toml-config",
    feature = "json-config",
    feature = "yaml-config",
    feature = "dotenv-config",
    feature = "properties-config",
    feature = "ini-config"
))]
use super::ConfigValue;
#[cfg(any(
    feature = "toml-config",
    feature = "json-config",
    feature = "yaml-config",
    feature = "dotenv-config",
    feature = "properties-config",
    feature = "ini-config"
))]
use super::settings::SettingsEntry;
use super::settings::SettingsMap;
use crate::error::{Result, WrCliError};

/// Serializes a nested settings tree into a string in the `ext` format.
#[allow(unused_variables)]
pub(super) fn serialize(values: &SettingsMap, ext: &str, path: &str) -> Result<String> {
    match ext {
        #[cfg(feature = "toml-config")]
        "toml" => to_toml(values, path),
        #[cfg(feature = "json-config")]
        "json" => to_json(values, path),
        #[cfg(feature = "yaml-config")]
        "yaml" | "yml" => Ok(to_yaml(values)),
        #[cfg(feature = "dotenv-config")]
        "env" | "dotenv" => Ok(to_dotenv(values)),
        #[cfg(feature = "properties-config")]
        "properties" | "props" | "prop" => Ok(to_properties(values)),
        #[cfg(feature = "ini-config")]
        "ini" => Ok(to_ini(values)),
        other => Err(WrCliError::UnsupportedConfigFormat(other.to_owned())),
    }
}

/// Flattens leaf values into a list of dot-notation keys.
#[cfg(any(
    feature = "dotenv-config",
    feature = "properties-config",
    feature = "ini-config"
))]
fn flatten<'a>(values: &'a SettingsMap, prefix: &str, out: &mut Vec<(String, &'a ConfigValue)>) {
    for (key, entry) in values {
        let full = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{}.{}", prefix, key)
        };
        match entry {
            SettingsEntry::Value(v) => out.push((full, v)),
            SettingsEntry::Map(m) => flatten(m, &full, out),
        }
    }
}

#[cfg(any(
    feature = "dotenv-config",
    feature = "properties-config",
    feature = "ini-config"
))]
fn scalar_string(value: &ConfigValue) -> String {
    match value {
        ConfigValue::String(s) => s.clone(),
        ConfigValue::Array(arr) => arr.iter().map(scalar_string).collect::<Vec<_>>().join(","),
        other => other.to_string_coerce().unwrap_or_default(),
    }
}

/// Escapes a value for single-line text formats (dotenv, properties, ini).
#[cfg(any(
    feature = "dotenv-config",
    feature = "properties-config",
    feature = "ini-config"
))]
fn escape_text(s: &str) -> String {
    let needs_quote = s.is_empty()
        || s.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '\\' | '#' | ';' | '=')
        });
    if !needs_quote {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(feature = "json-config")]
fn to_json(values: &SettingsMap, path: &str) -> Result<String> {
    serde_json::to_string_pretty(&json_value(values)).map_err(|e| WrCliError::ConfigParseError {
        path: path.to_owned(),
        source: e.to_string(),
    })
}

#[cfg(feature = "json-config")]
fn json_value(values: &SettingsMap) -> serde_json::Value {
    let mut object = serde_json::Map::new();
    for (key, entry) in values {
        object.insert(
            key.clone(),
            match entry {
                SettingsEntry::Value(v) => config_to_json(v),
                SettingsEntry::Map(m) => json_value(m),
            },
        );
    }
    serde_json::Value::Object(object)
}

#[cfg(feature = "json-config")]
fn config_to_json(value: &ConfigValue) -> serde_json::Value {
    match value {
        ConfigValue::Bool(b) => serde_json::Value::Bool(*b),
        ConfigValue::Int(i) => serde_json::Value::Number((*i).into()),
        ConfigValue::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        ConfigValue::String(s) => serde_json::Value::String(s.clone()),
        ConfigValue::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(config_to_json).collect())
        }
    }
}

#[cfg(feature = "toml-config")]
fn to_toml(values: &SettingsMap, path: &str) -> Result<String> {
    let table = toml::Value::Table(toml_table(values));
    toml::to_string_pretty(&table).map_err(|e| WrCliError::ConfigParseError {
        path: path.to_owned(),
        source: e.to_string(),
    })
}

#[cfg(feature = "toml-config")]
fn toml_table(values: &SettingsMap) -> toml::map::Map<String, toml::Value> {
    let mut table = toml::map::Map::new();
    for (key, entry) in values {
        table.insert(
            key.clone(),
            match entry {
                SettingsEntry::Value(v) => config_to_toml(v),
                SettingsEntry::Map(m) => toml::Value::Table(toml_table(m)),
            },
        );
    }
    table
}

#[cfg(feature = "toml-config")]
fn config_to_toml(value: &ConfigValue) -> toml::Value {
    match value {
        ConfigValue::Bool(b) => toml::Value::Boolean(*b),
        ConfigValue::Int(i) => toml::Value::Integer(*i),
        ConfigValue::Float(f) => toml::Value::Float(*f),
        ConfigValue::String(s) => toml::Value::String(s.clone()),
        ConfigValue::Array(arr) => toml::Value::Array(arr.iter().map(config_to_toml).collect()),
    }
}

#[cfg(feature = "dotenv-config")]
fn to_dotenv(values: &SettingsMap) -> String {
    let mut flat = Vec::new();
    flatten(values, "", &mut flat);
    let mut out = String::new();
    for (key, value) in flat {
        out.push_str(&format!(
            "{}={}\n",
            key.to_lowercase(),
            escape_text(&scalar_string(value))
        ));
    }
    out
}

#[cfg(feature = "properties-config")]
fn to_properties(values: &SettingsMap) -> String {
    let mut flat = Vec::new();
    flatten(values, "", &mut flat);
    let mut out = String::new();
    for (key, value) in flat {
        out.push_str(&format!(
            "{}={}\n",
            key.to_lowercase(),
            escape_text(&scalar_string(value))
        ));
    }
    out
}

#[cfg(feature = "ini-config")]
fn to_ini(values: &SettingsMap) -> String {
    let mut out = String::new();
    for (key, entry) in values {
        if let SettingsEntry::Value(v) = entry {
            out.push_str(&format!(
                "{}={}\n",
                key.to_lowercase(),
                escape_text(&scalar_string(v))
            ));
        }
    }
    write_ini_sections(values, "", &mut out);
    out
}

#[cfg(feature = "ini-config")]
fn write_ini_sections(values: &SettingsMap, prefix: &str, out: &mut String) {
    for (key, entry) in values {
        let SettingsEntry::Map(m) = entry else {
            continue;
        };
        let section = if prefix.is_empty() {
            key.to_lowercase()
        } else {
            format!("{}.{}", prefix, key.to_lowercase())
        };
        out.push_str(&format!("[{}]\n", section));
        for (child_key, child) in m {
            if let SettingsEntry::Value(v) = child {
                out.push_str(&format!(
                    "{}={}\n",
                    child_key.to_lowercase(),
                    escape_text(&scalar_string(v))
                ));
            }
        }
        out.push('\n');
        write_ini_sections(m, &section, out);
    }
}

#[cfg(feature = "yaml-config")]
fn to_yaml(values: &SettingsMap) -> String {
    let mut out = String::new();
    write_yaml_map(values, 0, &mut out);
    out
}

#[cfg(feature = "yaml-config")]
fn write_yaml_map(values: &SettingsMap, indent: usize, out: &mut String) {
    use std::fmt::Write as _;
    let pad = " ".repeat(indent);
    for (key, entry) in values {
        let k = yaml_key(key);
        match entry {
            SettingsEntry::Map(m) => {
                let _ = writeln!(out, "{pad}{k}:");
                write_yaml_map(m, indent + 2, out);
            }
            SettingsEntry::Value(ConfigValue::Array(arr)) if !arr.is_empty() => {
                let _ = writeln!(out, "{pad}{k}:");
                let item_pad = " ".repeat(indent + 2);
                for item in arr {
                    let _ = writeln!(out, "{item_pad}- {}", yaml_scalar(item));
                }
            }
            SettingsEntry::Value(v) => {
                let _ = writeln!(out, "{pad}{k}: {}", yaml_scalar(v));
            }
        }
    }
}

#[cfg(feature = "yaml-config")]
fn yaml_scalar(value: &ConfigValue) -> String {
    match value {
        ConfigValue::Bool(b) => b.to_string(),
        ConfigValue::Int(i) => i.to_string(),
        ConfigValue::Float(f) => f.to_string(),
        ConfigValue::String(s) => yaml_quoted(s),
        ConfigValue::Array(arr) => {
            let items: Vec<String> = arr.iter().map(yaml_scalar).collect();
            format!("[{}]", items.join(", "))
        }
    }
}

#[cfg(feature = "yaml-config")]
fn yaml_quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(feature = "yaml-config")]
fn yaml_key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if bare {
        key.to_owned()
    } else {
        yaml_quoted(key)
    }
}
