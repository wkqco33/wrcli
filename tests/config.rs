//! Integration tests for the Config system and Flag↔Config binding.

mod common;
use common::{EnvGuard, args, tempdir};

use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use wrcli::config::SettingsEntry;
use wrcli::{Command, Config, ConfigValue, Flag, FlagValue};

#[test]
fn config_default_value() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .with_config(Config::new().set_default("timeout", 30i64))
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("timeout").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 30);
}

#[test]
fn config_env_var_override() {
    let _g = EnvGuard::set("WRCLI_TEST_PORT", "9999");
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .with_config(
            Config::new()
                .set_default("port", 8080i64)
                .automatic_env()
                .set_env_prefix("WRCLI_TEST"),
        )
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("port").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 9999);
}

#[test]
fn raw_get_includes_env_layer() {
    let _g = EnvGuard::set("WRCLI_TEST_RAW_GET", "42");
    let val = Arc::new(Mutex::new(String::new()));
    let val2 = val.clone();
    Command::new("app")
        .with_config(
            Config::new()
                .set_default("raw_get", 0i64)
                .automatic_env()
                .set_env_prefix("WRCLI_TEST"),
        )
        .on_run(move |ctx| {
            *val2.lock().unwrap() = ctx
                .config
                .get("raw_get")
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_default();
        })
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), "42");
}

#[test]
fn config_explicit_env_binding() {
    let _g = EnvGuard::set("MY_CUSTOM_VAR", "hello");
    let val = Arc::new(Mutex::new(String::new()));
    let val2 = val.clone();
    Command::new("app")
        .with_config(Config::new().bind_env("greeting", "MY_CUSTOM_VAR"))
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_string("greeting").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), "hello");
}

#[cfg(feature = "toml-config")]
#[test]
fn config_toml_file() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("myapp.toml")).unwrap();
    writeln!(f, "[server]\nport = 7777\nhost = \"0.0.0.0\"").unwrap();

    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    let mut cfg = Config::new()
        .set_config_name("myapp")
        .set_config_type("toml")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("server.port").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 7777);
}

#[cfg(feature = "json-config")]
#[test]
fn config_json_file() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.json")).unwrap();
    writeln!(f, r#"{{"database": {{"url": "postgres://localhost/db"}}}}"#).unwrap();

    let val = Arc::new(Mutex::new(String::new()));
    let val2 = val.clone();
    let mut cfg = Config::new()
        .set_config_name("app")
        .set_config_type("json")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_string("database.url").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), "postgres://localhost/db");
}

#[test]
fn config_missing_file_is_error() {
    let mut cfg = Config::new()
        .set_config_name("nonexistent")
        .set_config_type("toml")
        .add_config_path("/tmp");
    let err = cfg.read_in_config().unwrap_err();
    assert!(matches!(err, wrcli::WrCliError::ConfigFileNotFound { .. }));
}

#[test]
fn config_unsupported_format_error() {
    let dir = tempdir();
    std::fs::File::create(dir.path().join("app.hcl")).unwrap();
    let mut cfg = Config::new()
        .set_config_name("app")
        .set_config_type("hcl")
        .add_config_path(dir.path().to_path_buf());
    let err = cfg.read_in_config().unwrap_err();
    assert!(matches!(err, wrcli::WrCliError::UnsupportedConfigFormat(_)));
}

#[test]
fn config_ctx_get_fallthrough_flags_then_config() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("port", 8080i64))
        .on_run(move |ctx| {
            *val2.lock().unwrap() = ctx.get_int("port").unwrap();
        })
        .execute_with(args("--port 3000"))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 3000);
}

#[test]
fn flag_value_visible_via_config_get() {
    let (flag_val, config_val) = (Arc::new(Mutex::new(0i64)), Arc::new(Mutex::new(0i64)));
    let (fv2, cv2) = (flag_val.clone(), config_val.clone());
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("port", 8080i64))
        .on_run(move |ctx| {
            *fv2.lock().unwrap() = ctx.flags.get_int("port").unwrap();
            *cv2.lock().unwrap() = ctx.config.get_int("port").unwrap();
        })
        .execute_with(args("--port 3000"))
        .unwrap();
    assert_eq!(*flag_val.lock().unwrap(), 3000);
    assert_eq!(
        *config_val.lock().unwrap(),
        3000,
        "flag should shadow config default"
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn flag_default_does_not_shadow_config_file() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.toml")).unwrap();
    writeln!(f, "port = 9090").unwrap();

    let config_val = Arc::new(Mutex::new(0i64));
    let cv2 = config_val.clone();
    let mut cfg = Config::new()
        .set_config_name("app")
        .set_config_type("toml")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(8080), "port"))
        .with_config(cfg)
        .on_run(move |ctx| {
            *cv2.lock().unwrap() = ctx.config.get_int("port").unwrap();
        })
        .execute_with(args(""))
        .unwrap();
    assert_eq!(
        *config_val.lock().unwrap(),
        9090,
        "flag default must not override config file"
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn flag_overrides_config_file_value() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.toml")).unwrap();
    writeln!(f, "port = 9090").unwrap();

    let config_val = Arc::new(Mutex::new(0i64));
    let cv2 = config_val.clone();
    let mut cfg = Config::new()
        .set_config_name("app")
        .set_config_type("toml")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(8080), "port"))
        .with_config(cfg)
        .on_run(move |ctx| {
            *cv2.lock().unwrap() = ctx.config.get_int("port").unwrap();
        })
        .execute_with(args("--port 5000"))
        .unwrap();
    assert_eq!(
        *config_val.lock().unwrap(),
        5000,
        "explicit flag must override config file"
    );
}

#[test]
fn persistent_flag_bound_into_config() {
    let config_val = Arc::new(Mutex::new(false));
    let cv2 = config_val.clone();
    Command::new("app")
        .persistent_flag(Flag::new("verbose", FlagValue::Bool(false), "verbose").short('v'))
        .subcommand(Command::new("sub").on_run(move |ctx| {
            *cv2.lock().unwrap() = ctx.config.get_bool("verbose").unwrap_or(false);
        }))
        .execute_with(args("sub --verbose"))
        .unwrap();
    assert!(
        *config_val.lock().unwrap(),
        "persistent flag should appear in config"
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn config_set_config_file_explicit_path() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("custom.toml")).unwrap();
    writeln!(f, "port = 1234").unwrap();

    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    let mut cfg = Config::new().set_config_file(dir.path().join("custom.toml"));
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("port").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 1234);
}

#[cfg(feature = "toml-config")]
#[test]
fn config_auto_detects_format_when_type_unset() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.toml")).unwrap();
    writeln!(f, "timeout = 42").unwrap();

    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    let mut cfg = Config::new()
        .set_config_name("app")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("timeout").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 42);
}

#[cfg(feature = "json-config")]
#[test]
fn config_auto_discovery_default_paths() {
    use std::io::Write;
    let home = tempdir();
    let cfg_dir = home.path().join(".config").join("myapp");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    let mut f = std::fs::File::create(cfg_dir.join("myapp.json")).unwrap();
    writeln!(f, r#"{{"host": "auto.example.com"}}"#).unwrap();

    // XDG_CONFIG_HOME must also be pinned to the temp path so that discovery of
    // `~/.config/<name>` is verified deterministically, independent of the external CI environment
    // (default XDG settings).
    let _g = EnvGuard::set_many(&[
        ("HOME", home.path().to_str().unwrap()),
        (
            "XDG_CONFIG_HOME",
            home.path().join(".config").to_str().unwrap(),
        ),
    ]);

    let val = Arc::new(Mutex::new(String::new()));
    let val2 = val.clone();
    let mut cfg = Config::new().set_config_name("myapp").automatic_env();
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_string("host").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), "auto.example.com");
}

#[test]
fn config_seeds_flag_default_when_flag_unset() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("port", 8080i64))
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.flags.get_int("port").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(
        *val.lock().unwrap(),
        8080,
        "flag value should fall back to config when not explicitly set"
    );
}

#[test]
fn config_does_not_seed_flag_when_explicitly_set() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("port", 8080i64))
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.flags.get_int("port").unwrap())
        .execute_with(args("--port 3000"))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 3000);
}

#[cfg(feature = "yaml-config")]
#[test]
fn config_yaml_file() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.yaml")).unwrap();
    writeln!(f, "server:\n  host: example.com\n  port: 4321").unwrap();

    let val = Arc::new(Mutex::new(String::new()));
    let val2 = val.clone();
    let mut cfg = Config::new()
        .set_config_name("app")
        .set_config_type("yaml")
        .add_config_path(dir.path().to_path_buf());
    cfg.read_in_config().unwrap();

    Command::new("app")
        .with_config(cfg)
        .on_run(move |ctx| {
            let host = ctx.config.get_string("server.host").unwrap();
            let port = ctx.config.get_int("server.port").unwrap();
            *val2.lock().unwrap() = format!("{}:{}", host, port);
        })
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), "example.com:4321");
}

// ── Phase 1: set / is_set / alias / delimiter / env options ─────────────────────

#[test]
fn set_overrides_default_and_env() {
    let _g = EnvGuard::set("WRCLI_SET_PORT", "1111");
    let cfg = Config::new()
        .set_default("port", 1i64)
        .automatic_env()
        .set_env_prefix("WRCLI_SET")
        .set("port", 9999i64);
    assert_eq!(cfg.get_int("port"), Some(9999));
}

#[test]
fn set_overrides_explicit_cli_flag() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set("port", 9999i64))
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("port").unwrap_or(0))
        .execute_with(args("--port 1234"))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 9999);
}

#[test]
fn is_set_reflects_all_layers() {
    let _g = EnvGuard::set("WRCLI_ISSET_FLAG", "x");
    let cfg = Config::new()
        .set_default("a", 1i64)
        .set("b", 2i64)
        .automatic_env()
        .set_env_prefix("WRCLI_ISSET");
    assert!(cfg.is_set("a"), "default layer");
    assert!(cfg.is_set("b"), "explicit layer");
    assert!(cfg.is_set("flag"), "env layer");
    assert!(!cfg.is_set("missing"));
}

#[test]
fn register_alias_resolves_to_canonical_key() {
    let cfg = Config::new()
        .set_default("server.port", 8080i64)
        .register_alias("port", "server.port");
    assert_eq!(cfg.get_int("port"), Some(8080));
}

#[test]
fn register_alias_before_default_stores_canonical_key() {
    let cfg = Config::new()
        .register_alias("port", "server.port")
        .set_default("port", 8080i64);
    assert_eq!(cfg.get_int("server.port"), Some(8080));
}

#[test]
fn register_alias_chain_resolves() {
    let cfg = Config::new()
        .set_default("server.port", 8080i64)
        .register_alias("p", "port")
        .register_alias("port", "server.port");
    assert_eq!(cfg.get_int("p"), Some(8080));
}

#[test]
fn custom_key_delimiter_accesses_nested_keys() {
    let cfg = Config::new()
        .set_key_delimiter('/')
        .set_default("server.port", 8080i64);
    assert_eq!(cfg.get_int("server/port"), Some(8080));
}

#[test]
fn custom_env_key_replacer_maps_separator() {
    let _g = EnvGuard::set("WRCLI_REPL_DB__PORT", "1234");
    let cfg = Config::new()
        .automatic_env()
        .set_env_prefix("WRCLI_REPL")
        .set_env_key_replacer(&[(".", "__")]);
    assert_eq!(cfg.get_int("db.port"), Some(1234));
}

#[test]
fn allow_empty_env_default_uses_empty_value() {
    let _g = EnvGuard::set("WRCLI_EMPTY_VAL", "");
    let cfg = Config::new()
        .set_default("val", "fallback")
        .automatic_env()
        .set_env_prefix("WRCLI_EMPTY");
    assert_eq!(cfg.get_string("val"), Some(String::new()));
}

#[test]
fn allow_empty_env_false_falls_back_to_default() {
    let _g = EnvGuard::set("WRCLI_EMPTY_VAL", "");
    let cfg = Config::new()
        .set_default("val", "fallback")
        .automatic_env()
        .set_env_prefix("WRCLI_EMPTY")
        .allow_empty_env(false);
    assert_eq!(cfg.get_string("val"), Some("fallback".to_owned()));
}

// ── Phase 1: additional getters ─────────────────────────────────────────────────────

#[test]
fn get_int64_and_uint() {
    let cfg = Config::new()
        .set_default("a", 42i64)
        .set_default("neg", -1i64);
    assert_eq!(cfg.get_int64("a"), Some(42));
    assert_eq!(cfg.get_uint("a"), Some(42));
    assert_eq!(cfg.get_uint("neg"), None);
}

#[test]
fn get_string_slice_matches_string_vec() {
    let cfg = Config::new().set_default("tags", vec!["a", "b"]);
    assert_eq!(
        cfg.get_string_slice("tags"),
        Some(vec!["a".to_owned(), "b".to_owned()])
    );
}

#[test]
fn get_duration_parses_go_style_strings() {
    let cfg = Config::new()
        .set_default("timeout", "1h30m")
        .set_default("poll", "250ms")
        .set_default("secs", "30s");
    assert_eq!(cfg.get_duration("timeout"), Some(Duration::from_secs(5400)));
    assert_eq!(cfg.get_duration("poll"), Some(Duration::from_millis(250)));
    assert_eq!(cfg.get_duration("secs"), Some(Duration::from_secs(30)));
}

#[test]
fn get_duration_numeric_is_seconds() {
    let cfg = Config::new().set_default("t", 5i64);
    assert_eq!(cfg.get_duration("t"), Some(Duration::from_secs(5)));
}

#[test]
fn get_duration_invalid_returns_none() {
    let cfg = Config::new()
        .set_default("bare", "30")
        .set_default("junk", "not-a-duration");
    assert_eq!(cfg.get_duration("bare"), None);
    assert_eq!(cfg.get_duration("junk"), None);
}

#[test]
fn get_size_in_bytes_parses_units() {
    let cfg = Config::new()
        .set_default("a", "512")
        .set_default("b", "1KB")
        .set_default("c", "1.5MB")
        .set_default("d", "2GiB")
        .set_default("e", 4096i64);
    assert_eq!(cfg.get_size_in_bytes("a"), Some(512));
    assert_eq!(cfg.get_size_in_bytes("b"), Some(1024));
    assert_eq!(cfg.get_size_in_bytes("c"), Some(1_572_864));
    assert_eq!(cfg.get_size_in_bytes("d"), Some(2 * 1024 * 1024 * 1024));
    assert_eq!(cfg.get_size_in_bytes("e"), Some(4096));
}

#[test]
fn get_time_parses_unix_and_rfc3339() {
    let cfg = Config::new()
        .set_default("unix", 1_700_000_000i64)
        .set_default("rfc", "2023-11-14T22:13:20Z");
    let expected = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    assert_eq!(cfg.get_time("unix"), Some(expected));
    assert_eq!(cfg.get_time("rfc"), Some(expected));
}

#[test]
fn get_time_parses_offset_and_fraction() {
    let cfg = Config::new().set_default("t", "2023-11-15T07:13:20.500+09:00");
    let expected = UNIX_EPOCH + Duration::from_secs(1_700_000_000) + Duration::from_millis(500);
    assert_eq!(cfg.get_time("t"), Some(expected));
}

// ── Phase 2: all_keys / all_settings / map getter / sub / merge ──────────────

#[test]
fn all_keys_lists_sorted_union_of_layers() {
    let cfg = Config::new()
        .set_default("b", 1i64)
        .set("a", 2i64)
        .bind_env("token", "WRCLI_ALLKEYS_TOKEN");
    assert_eq!(
        cfg.all_keys(),
        vec!["a".to_owned(), "b".to_owned(), "token".to_owned()]
    );
}

#[test]
fn all_settings_reconstructs_nested_tree() {
    let cfg = Config::new()
        .set_default("server.host", "127.0.0.1")
        .set_default("server.port", 8080i64);
    let settings = cfg.all_settings();
    match settings.get("server") {
        Some(SettingsEntry::Map(inner)) => {
            assert_eq!(
                inner.get("host"),
                Some(&SettingsEntry::Value(ConfigValue::String(
                    "127.0.0.1".to_owned()
                )))
            );
            assert_eq!(
                inner.get("port"),
                Some(&SettingsEntry::Value(ConfigValue::Int(8080)))
            );
        }
        other => panic!("expected nested map, got {other:?}"),
    }
}

#[test]
fn get_string_map_string_returns_children() {
    let cfg = Config::new()
        .set_default("server.host", "127.0.0.1")
        .set_default("server.port", 8080i64);
    let map = cfg.get_string_map_string("server").unwrap();
    assert_eq!(map.get("host").map(String::as_str), Some("127.0.0.1"));
    assert_eq!(map.get("port").map(String::as_str), Some("8080"));
    assert!(cfg.get_string_map_string("missing").is_none());
}

#[test]
fn get_string_map_string_slice_returns_arrays() {
    let cfg = Config::new().set_default("allowed.ips", vec!["a", "b"]);
    let map = cfg.get_string_map_string_slice("allowed").unwrap();
    assert_eq!(map.get("ips"), Some(&vec!["a".to_owned(), "b".to_owned()]));
}

#[test]
fn sub_scopes_keys_to_prefix() {
    let cfg = Config::new()
        .set_default("server.host", "127.0.0.1")
        .set_default("server.port", 8080i64)
        .set_default("other", 1i64);
    let sub = cfg.sub("server");
    assert_eq!(sub.get_string("host"), Some("127.0.0.1".to_owned()));
    assert_eq!(sub.get_int("port"), Some(8080));
    assert_eq!(sub.get_int("other"), None);
}

#[cfg(feature = "toml-config")]
#[test]
fn read_config_from_reader_uses_config_type() {
    let mut cfg = Config::new().set_config_type("toml");
    cfg.read_config("[server]\nport = 9000\n".as_bytes())
        .unwrap();
    assert_eq!(cfg.get_int("server.port"), Some(9000));
}

#[cfg(feature = "toml-config")]
#[test]
fn merge_in_config_keeps_existing_values() {
    use std::io::Write;
    let dir = tempdir();
    let path = dir.path().join("extra.toml");
    let mut f = std::fs::File::create(&path).unwrap();
    writeln!(f, "port = 9999\nhost = \"merged\"").unwrap();
    drop(f);

    let mut cfg = Config::new().set_config_type("toml");
    cfg.read_config("port = 1111\n".as_bytes()).unwrap();
    cfg.merge_in_config(&path).unwrap();
    assert_eq!(cfg.get_int("port"), Some(1111));
    assert_eq!(cfg.get_string("host"), Some("merged".to_owned()));
}

#[test]
fn merge_config_map_adds_absent_keys() {
    let mut cfg = Config::new().set_default("a", 1i64);
    cfg.merge_config_map([("b".to_owned(), ConfigValue::Int(2))]);
    assert_eq!(cfg.get_int("b"), Some(2));
    assert_eq!(cfg.get_int("a"), Some(1));
}

// ── Phase 3: new formats & writing ────────────────────────────────────────────────

#[cfg(feature = "dotenv-config")]
#[test]
fn dotenv_file_parses() {
    let mut cfg = Config::new().set_config_type("dotenv");
    cfg.read_config("PORT=9000\n# comment\nHOST=\"x\"\n".as_bytes())
        .unwrap();
    assert_eq!(cfg.get_int("port"), Some(9000));
    assert_eq!(cfg.get_string("host"), Some("x".to_owned()));
}

#[cfg(feature = "properties-config")]
#[test]
fn properties_file_parses() {
    let mut cfg = Config::new().set_config_type("properties");
    cfg.read_config("server.port=9000\n# comment\nname: app\n".as_bytes())
        .unwrap();
    assert_eq!(cfg.get_int("server.port"), Some(9000));
    assert_eq!(cfg.get_string("name"), Some("app".to_owned()));
}

#[cfg(feature = "ini-config")]
#[test]
fn ini_file_parses_sections() {
    let mut cfg = Config::new().set_config_type("ini");
    cfg.read_config("[server]\nport=9000\n\n[db]\nurl=x\n".as_bytes())
        .unwrap();
    assert_eq!(cfg.get_int("server.port"), Some(9000));
    assert_eq!(cfg.get_string("db.url"), Some("x".to_owned()));
}

#[cfg(feature = "json-config")]
#[test]
fn write_config_as_json_roundtrip() {
    let dir = tempdir();
    let path = dir.path().join("out.json");
    Config::new()
        .set_default("server.port", 8080i64)
        .write_config_as(&path)
        .unwrap();

    let mut loaded = Config::new().set_config_type("json");
    loaded
        .read_config(std::fs::read_to_string(&path).unwrap().as_bytes())
        .unwrap();
    assert_eq!(loaded.get_int("server.port"), Some(8080));
}

#[cfg(feature = "toml-config")]
#[test]
fn write_config_as_toml_roundtrip() {
    let dir = tempdir();
    let path = dir.path().join("out.toml");
    Config::new()
        .set_default("server.port", 8080i64)
        .write_config_as(&path)
        .unwrap();

    let mut loaded = Config::new().set_config_type("toml");
    loaded
        .read_config(std::fs::read_to_string(&path).unwrap().as_bytes())
        .unwrap();
    assert_eq!(loaded.get_int("server.port"), Some(8080));
}

#[cfg(feature = "json-config")]
#[test]
fn safe_write_config_as_refuses_existing() {
    let dir = tempdir();
    let path = dir.path().join("exists.json");
    std::fs::write(&path, "{}").unwrap();
    let err = Config::new()
        .set_default("a", 1i64)
        .safe_write_config_as(&path)
        .unwrap_err();
    assert!(matches!(err, wrcli::WrCliError::ConfigFileExists(_)));
}

// ── Phase 4: Unmarshal (serde) ───────────────────────────────────────────────

#[cfg(feature = "serde")]
#[derive(Debug, PartialEq, serde::Deserialize)]
struct ServerConfig {
    host: String,
    port: i64,
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_struct_with_defaults() {
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct App {
        server: ServerConfig,
        debug: bool,
        #[serde(default)]
        tags: Vec<String>,
    }

    let cfg = Config::new()
        .set_default("server.host", "127.0.0.1")
        .set_default("server.port", 8080i64)
        .set_default("debug", true);

    let app: App = cfg.unmarshal().unwrap();
    assert_eq!(
        app.server,
        ServerConfig {
            host: "127.0.0.1".to_owned(),
            port: 8080
        }
    );
    assert!(app.debug);
    assert!(app.tags.is_empty());
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_vec_and_option() {
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct App {
        tags: Vec<String>,
        note: Option<String>,
    }

    let cfg = Config::new().set_default("tags", vec!["a", "b"]);
    let app: App = cfg.unmarshal().unwrap();
    assert_eq!(app.tags, vec!["a".to_owned(), "b".to_owned()]);
    assert_eq!(app.note, None);
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_key_scopes_to_subtree() {
    let cfg = Config::new()
        .set_default("server.host", "h")
        .set_default("server.port", 1i64);
    let server: ServerConfig = cfg.unmarshal_key("server").unwrap();
    assert_eq!(
        server,
        ServerConfig {
            host: "h".to_owned(),
            port: 1
        }
    );
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_unit_enum_variant() {
    #[derive(Debug, PartialEq, serde::Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Level {
        Info,
        Debug,
    }
    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Log {
        level: Level,
    }

    let cfg = Config::new().set_default("log.level", "debug");
    let log: Log = cfg.unmarshal_key("log").unwrap();
    assert_eq!(log.level, Level::Debug);
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_type_mismatch_errors() {
    #[allow(dead_code)]
    #[derive(Debug, serde::Deserialize)]
    struct App {
        port: i64,
    }
    let cfg = Config::new().set_default("port", "not-a-number");
    assert!(cfg.unmarshal::<App>().is_err());
}

#[cfg(feature = "serde")]
#[test]
fn unmarshal_missing_key_errors() {
    let cfg = Config::new();
    assert!(cfg.unmarshal_key::<ServerConfig>("server").is_err());
}

// ── Phase 5: WatchConfig ─────────────────────────────────────────────────────

#[cfg(feature = "toml-config")]
#[test]
fn watch_config_requires_loaded_file_and_callback() {
    let mut cfg = Config::new();
    assert!(cfg.watch_config().is_err(), "no file/callback");

    let dir = tempdir();
    let path = dir.path().join("w.toml");
    std::fs::write(&path, "port = 1\n").unwrap();
    let mut cfg = Config::new().set_config_file(&path);
    cfg.read_in_config().unwrap();
    assert!(cfg.watch_config().is_err(), "callback missing");
}

#[cfg(feature = "toml-config")]
#[test]
fn watch_config_invokes_callback_on_change() {
    let dir = tempdir();
    let path = dir.path().join("watch.toml");
    std::fs::write(&path, "port = 1\n").unwrap();

    let mut cfg = Config::new()
        .set_config_file(&path)
        .set_watch_interval(Duration::from_millis(20));
    cfg.read_in_config().unwrap();

    let hits = Arc::new(Mutex::new(0usize));
    let hits2 = hits.clone();
    let mut cfg = cfg.on_config_change(move |c| {
        assert_eq!(c.get_int("port"), Some(2));
        *hits2.lock().unwrap() += 1;
    });

    let _watcher = cfg.watch_config().unwrap();
    std::fs::write(&path, "port = 2\n").unwrap();

    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while *hits.lock().unwrap() == 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(*hits.lock().unwrap() >= 1, "callback was not invoked");
}

// ── Flag is_set correctness & CommandContext getter parity ────────────────────────

#[test]
fn flag_is_set_false_when_seeded_from_config() {
    let (is_set, value) = (Arc::new(Mutex::new(true)), Arc::new(Mutex::new(0i64)));
    let (is_set2, value2) = (is_set.clone(), value.clone());
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("port", 8080i64))
        .on_run(move |ctx| {
            *is_set2.lock().unwrap() = ctx.flags.is_set("port");
            *value2.lock().unwrap() = ctx.flags.get_int("port").unwrap();
        })
        .execute_with(args(""))
        .unwrap();
    assert!(
        !*is_set.lock().unwrap(),
        "config seed must not count as user-set"
    );
    assert_eq!(*value.lock().unwrap(), 8080, "value is still seeded");
}

#[test]
fn context_typed_getters_fall_through_to_config() {
    let out = Arc::new(Mutex::new(String::new()));
    let out2 = out.clone();
    Command::new("app")
        .with_config(
            Config::new()
                .set_default("timeout", "30s")
                .set_default("ratio", 1.5f64)
                .set_default("limit", 12i64)
                .set_default("nums", vec![1i64, 2, 3])
                .set_default("tags", vec!["a", "b"])
                .set_default("max_size", "1KB")
                .set_default("server.host", "127.0.0.1"),
        )
        .on_run(move |ctx| {
            let duration = ctx.get_duration("timeout").unwrap();
            let ratio = ctx.get_float("ratio").unwrap();
            let limit = ctx.get_uint("limit").unwrap();
            let nums = ctx.get_int_vec("nums").unwrap();
            let tags = ctx.get_string_vec("tags").unwrap();
            let size = ctx.get_size_in_bytes("max_size").unwrap();
            let host = ctx
                .get_string_map("server")
                .and_then(|m| m.get("host").cloned());
            *out2.lock().unwrap() = format!(
                "{:?}|{}|{}|{:?}|{}|{}|{}",
                duration,
                ratio,
                limit,
                nums,
                tags.join(","),
                size,
                matches!(host, Some(wrcli::config::SettingsEntry::Value(_)))
            );
        })
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*out.lock().unwrap(), "30s|1.5|12|[1, 2, 3]|a,b|1024|true");
}

#[test]
fn context_is_set_reflects_flag_and_config() {
    let out = Arc::new(Mutex::new(String::new()));
    let out2 = out.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(Config::new().set_default("timeout", 5i64))
        .on_run(move |ctx| {
            *out2.lock().unwrap() = format!(
                "{},{},{}",
                ctx.is_set("port"),
                ctx.is_set("timeout"),
                ctx.is_set("missing")
            );
        })
        .execute_with(args("--port 3000"))
        .unwrap();
    assert_eq!(*out.lock().unwrap(), "true,true,false");
}

// ── Regression: parsers must not panic on malformed user input ───────────────

#[test]
fn get_duration_handles_multibyte_units() {
    let cfg = Config::new()
        .set_default("micro", "5µs")
        .set_default("bad", "5é");
    assert_eq!(cfg.get_duration("micro"), Some(Duration::from_micros(5)));
    assert_eq!(cfg.get_duration("bad"), None);
}

#[test]
fn get_time_rejects_short_offsets() {
    let cfg = Config::new()
        .set_default("a", "2020-01-01T00:00:00+")
        .set_default("b", "2020-01-01T00:00:00+01")
        .set_default("c", "2020-01-01T00:00:00+01:00");
    assert_eq!(cfg.get_time("a"), None);
    assert_eq!(cfg.get_time("b"), None);
    assert!(cfg.get_time("c").is_some());
}

// ── Regression: config → flag seeding coerces string/env values ──────────────

#[test]
fn config_seeds_bool_and_int_flags_from_env_strings() {
    let _g = EnvGuard::set_many(&[
        ("WRCLI_TEST_COERCE_DEBUG", "true"),
        ("WRCLI_TEST_COERCE_PORT", "8080"),
    ]);
    let (b, i) = (Arc::new(Mutex::new(false)), Arc::new(Mutex::new(0i64)));
    let (b2, i2) = (b.clone(), i.clone());
    Command::new("app")
        .flag(Flag::new("debug", FlagValue::Bool(false), "debug"))
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(
            Config::new()
                .set_default("debug", false)
                .set_default("port", 0i64)
                .automatic_env()
                .set_env_prefix("WRCLI_TEST_COERCE"),
        )
        .on_run(move |ctx| {
            *b2.lock().unwrap() = ctx.flags.get_bool("debug").unwrap();
            *i2.lock().unwrap() = ctx.flags.get_int("port").unwrap();
        })
        .execute_with(args(""))
        .unwrap();
    assert!(*b.lock().unwrap());
    assert_eq!(*i.lock().unwrap(), 8080);
}

#[test]
fn config_seeds_float_flag_from_integer_value() {
    let out = Arc::new(Mutex::new(0f64));
    let out2 = out.clone();
    Command::new("app")
        .flag(Flag::new("ratio", FlagValue::Float(0.0), "ratio"))
        .with_config(Config::new().set_default("ratio", 2i64))
        .on_run(move |ctx| *out2.lock().unwrap() = ctx.flags.get_float("ratio").unwrap())
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*out.lock().unwrap(), 2.0);
}

#[test]
fn config_seeds_string_vec_flag_from_string() {
    let out: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
    let out2 = out.clone();
    Command::new("app")
        .flag(Flag::new("tag", FlagValue::StringVec(vec![]), "tags"))
        .with_config(Config::new().set_default("tag", "a,b"))
        .on_run(move |ctx| {
            *out2.lock().unwrap() = ctx.flags.get_string_vec("tag").unwrap_or_default().to_vec();
        })
        .execute_with(args(""))
        .unwrap();
    assert_eq!(*out.lock().unwrap(), vec!["a,b"]);
}

// ── Regression: CLI flag binding uses canonical config keys ──────────────────

#[test]
fn flag_binding_respects_custom_delimiter() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("server-port", FlagValue::Int(0), "port"))
        .with_config(
            Config::new()
                .set_key_delimiter('-')
                .set_default("server-port", 8080i64),
        )
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("server.port").unwrap())
        .execute_with(args("--server-port 3000"))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 3000);
}

#[test]
fn flag_binding_resolves_registered_alias() {
    let val = Arc::new(Mutex::new(0i64));
    let val2 = val.clone();
    Command::new("app")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .with_config(
            Config::new()
                .register_alias("port", "server.port")
                .set_default("server.port", 8080i64),
        )
        .on_run(move |ctx| *val2.lock().unwrap() = ctx.config.get_int("server.port").unwrap())
        .execute_with(args("--port 3000"))
        .unwrap();
    assert_eq!(*val.lock().unwrap(), 3000);
}

#[cfg(all(unix, feature = "toml-config"))]
#[test]
fn safe_write_rejects_dangling_symlink() {
    let dir = tempdir();
    let target = dir.path().join("real.toml");
    let link = dir.path().join("config.toml");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let err = Config::new().safe_write_config_as(&link).unwrap_err();
    assert!(
        matches!(
            err,
            wrcli::WrCliError::ConfigFileExists(_) | wrcli::WrCliError::Io(_)
        ),
        "got {err:?}"
    );
    assert!(!target.exists(), "wrote through dangling symlink");
}

#[cfg(all(
    feature = "ini-config",
    feature = "dotenv-config",
    feature = "properties-config"
))]
#[test]
fn unsupported_config_format_lists_all_text_formats() {
    let msg = wrcli::WrCliError::UnsupportedConfigFormat("xml".to_owned()).to_string();
    for fmt in ["ini", "dotenv", "properties"] {
        assert!(msg.contains(fmt), "missing {fmt} in: {msg}");
    }
}

#[test]
fn env_getters_trim_and_normalize() {
    let _g = EnvGuard::set_many(&[
        ("WRCLI_TEST_TRIM_INT", " 42 "),
        ("WRCLI_TEST_TRIM_FLOAT", " 1.5 "),
        ("WRCLI_TEST_TRIM_BOOL", " TRUE "),
    ]);
    let cfg = Config::new()
        .set_default("int", 0i64)
        .set_default("float", 0.0)
        .set_default("bool", false)
        .automatic_env()
        .set_env_prefix("WRCLI_TEST_TRIM");
    assert_eq!(cfg.get_int("int"), Some(42));
    assert_eq!(cfg.get_float("float"), Some(1.5));
    assert_eq!(cfg.get_bool("bool"), Some(true));
}

#[cfg(feature = "toml-config")]
#[test]
fn set_config_type_is_case_insensitive() {
    use std::io::Write;
    let dir = tempdir();
    let mut f = std::fs::File::create(dir.path().join("app.toml")).unwrap();
    writeln!(f, "port = 1234").unwrap();
    let mut cfg = Config::new()
        .set_config_type("TOML")
        .set_config_name("app")
        .add_config_path(dir.path());
    cfg.read_in_config().unwrap();
    assert_eq!(cfg.get_int("port"), Some(1234));
}

#[test]
fn rfc3339_rejects_impossible_dates() {
    let cfg = Config::new()
        .set_default("bad", "2020-02-31T00:00:00Z")
        .set_default("leap", "2020-02-29T00:00:00Z")
        .set_default("nonleap", "2021-02-29T00:00:00Z");
    assert_eq!(cfg.get_time("bad"), None);
    assert!(cfg.get_time("leap").is_some());
    assert_eq!(cfg.get_time("nonleap"), None);
}

#[test]
fn sub_rebases_parent_aliases() {
    let cfg = Config::new()
        .register_alias("p", "server.port")
        .set_default("server.port", 8080i64);
    let sub = cfg.sub("server");
    assert_eq!(sub.get_int("p"), Some(8080));
}

#[cfg(feature = "dotenv-config")]
#[test]
fn dotenv_write_roundtrip_escapes_special_values() {
    let dir = tempdir();
    let path = dir.path().join("out.env");
    let cfg = Config::new()
        .set("greeting", "hello \"world\"\nline2")
        .set("tags", vec!["a".to_owned(), "b".to_owned()]);
    cfg.write_config_as(&path).unwrap();
    let mut loaded = Config::new()
        .set_config_type("dotenv")
        .set_config_file(path.clone());
    loaded.read_in_config().unwrap();
    assert_eq!(
        loaded.get_string("greeting").as_deref(),
        Some("hello \"world\"\nline2")
    );
    assert_eq!(
        loaded.get_string_vec("tags"),
        Some(vec!["a".to_owned(), "b".to_owned()])
    );
}

#[cfg(feature = "properties-config")]
#[test]
fn properties_write_roundtrip_nested_and_escaped() {
    let dir = tempdir();
    let path = dir.path().join("out.properties");
    let cfg = Config::new()
        .set("server.host", "a b")
        .set("server.note", "line1\nline2\\end");
    cfg.write_config_as(&path).unwrap();
    let mut loaded = Config::new()
        .set_config_type("properties")
        .set_config_file(path.clone());
    loaded.read_in_config().unwrap();
    assert_eq!(loaded.get_string("server.host").as_deref(), Some("a b"));
    assert_eq!(
        loaded.get_string("server.note").as_deref(),
        Some("line1\nline2\\end")
    );
}

#[cfg(feature = "ini-config")]
#[test]
fn ini_write_roundtrip_nested_sections() {
    let dir = tempdir();
    let path = dir.path().join("out.ini");
    let cfg = Config::new()
        .set("top", "x")
        .set("a.b.c", "v")
        .set("a.b.d", "w");
    cfg.write_config_as(&path).unwrap();
    let mut loaded = Config::new()
        .set_config_type("ini")
        .set_config_file(path.clone());
    loaded.read_in_config().unwrap();
    assert_eq!(loaded.get_string("top").as_deref(), Some("x"));
    assert_eq!(loaded.get_string("a.b.c").as_deref(), Some("v"));
    assert_eq!(loaded.get_string("a.b.d").as_deref(), Some("w"));
}

#[cfg(feature = "json-config")]
#[test]
fn json_array_of_objects_is_rejected() {
    let mut cfg = Config::new().set_config_type("json");
    let err = cfg
        .read_config(r#"{"items":[{"name":"a"}]}"#.as_bytes())
        .unwrap_err();
    assert!(
        matches!(err, wrcli::WrCliError::ConfigArrayNotScalar { .. }),
        "got {err:?}"
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn toml_array_of_tables_is_rejected() {
    let mut cfg = Config::new().set_config_type("toml");
    let err = cfg
        .read_config("[[items]]\nname = \"a\"\n".as_bytes())
        .unwrap_err();
    assert!(
        matches!(err, wrcli::WrCliError::ConfigArrayNotScalar { .. }),
        "got {err:?}"
    );
}

#[cfg(feature = "yaml-config")]
#[test]
fn yaml_array_of_objects_is_rejected() {
    let mut cfg = Config::new().set_config_type("yaml");
    let err = cfg
        .read_config("items:\n  - name: a\n".as_bytes())
        .unwrap_err();
    assert!(
        matches!(err, wrcli::WrCliError::ConfigArrayNotScalar { .. }),
        "got {err:?}"
    );
}

#[cfg(feature = "yaml-config")]
#[test]
fn yaml_write_roundtrip() {
    let dir = tempdir();
    let path = dir.path().join("out.yaml");
    let cfg = Config::new()
        .set("server.host", "127.0.0.1")
        .set("server.port", 8080i64)
        .set("debug", true)
        .set("ratio", 1.5)
        .set("tags", vec!["a".to_owned(), "b".to_owned()]);
    cfg.write_config_as(&path).unwrap();
    let mut loaded = Config::new()
        .set_config_type("yaml")
        .set_config_file(path.clone());
    loaded.read_in_config().unwrap();
    assert_eq!(
        loaded.get_string("server.host").as_deref(),
        Some("127.0.0.1")
    );
    assert_eq!(loaded.get_int("server.port"), Some(8080));
    assert_eq!(loaded.get_bool("debug"), Some(true));
    assert_eq!(loaded.get_float("ratio"), Some(1.5));
    assert_eq!(
        loaded.get_string_vec("tags"),
        Some(vec!["a".to_owned(), "b".to_owned()])
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn watch_config_records_reload_error_and_recovers() {
    let dir = tempdir();
    let path = dir.path().join("watch_err.toml");
    std::fs::write(&path, "port = 1\n").unwrap();
    let mut cfg = Config::new()
        .set_config_file(&path)
        .set_watch_interval(Duration::from_millis(10));
    cfg.read_in_config().unwrap();
    let hits = Arc::new(Mutex::new(0usize));
    let hits2 = hits.clone();
    let mut cfg = cfg.on_config_change(move |_| *hits2.lock().unwrap() += 1);
    let watcher = cfg.watch_config().unwrap();

    std::fs::write(&path, "port = \n").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while watcher.last_error().is_none() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    let err = watcher.last_error().expect("reload error not recorded");
    assert!(err.contains("watch_err.toml"), "error lacks path: {err}");

    std::fs::write(&path, "port = 3\n").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while (watcher.last_error().is_some() || *hits.lock().unwrap() == 0)
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(watcher.last_error().is_none(), "error not cleared");
    assert!(
        *hits.lock().unwrap() >= 1,
        "callback did not fire after fix"
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn dropping_watcher_stops_quickly_even_with_long_interval() {
    let dir = tempdir();
    let path = dir.path().join("watch_stop.toml");
    std::fs::write(&path, "port = 1\n").unwrap();
    let mut cfg = Config::new()
        .set_config_file(&path)
        .set_watch_interval(Duration::from_secs(5));
    cfg.read_in_config().unwrap();
    let mut cfg = cfg.on_config_change(|_| {});
    let watcher = cfg.watch_config().unwrap();
    let start = std::time::Instant::now();
    drop(watcher);
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "stop took {:?}",
        start.elapsed()
    );
}

#[cfg(feature = "toml-config")]
#[test]
fn config_parse_error_exposes_path_and_source() {
    use std::error::Error;
    let mut cfg = Config::new().set_config_type("toml");
    let err = cfg.read_config("port = \n".as_bytes()).unwrap_err();
    assert!(matches!(err, wrcli::WrCliError::ConfigParseError { .. }));
    assert!(err.to_string().contains("<reader>"), "{err}");
    assert!(err.source().is_some(), "parse error lost its cause");
}

#[cfg(feature = "serde")]
#[test]
fn deserialize_error_exposes_source() {
    use std::error::Error;
    #[allow(dead_code)]
    #[derive(Debug, serde::Deserialize)]
    struct App {
        port: i64,
    }
    let cfg = Config::new().set_default("port", "not-a-number");
    let err = cfg.unmarshal::<App>().unwrap_err();
    assert!(matches!(err, wrcli::WrCliError::ConfigDeserializeError(_)));
    assert!(err.source().is_some(), "deserialize error lost its cause");
}
