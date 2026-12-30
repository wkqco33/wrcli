//! Completion script generation integration tests.

use wrcli::{Command, Flag, FlagValue};

fn app() -> Command {
    Command::new("myapp")
        .flag(Flag::new("verbose", FlagValue::Bool(false), "verbose").short('v'))
        .subcommand(Command::new("serve").flag(Flag::new("port", FlagValue::Int(0), "port")))
        .subcommand(Command::new("config"))
}

#[test]
fn bash_completion_contains_subcommands() {
    let script = app().gen_completion("bash").unwrap();
    assert!(script.contains("myapp"));
    assert!(script.contains("serve"));
    assert!(script.contains("config"));
}

#[test]
fn bash_completion_contains_flags() {
    let script = app().gen_completion("bash").unwrap();
    assert!(script.contains("--verbose"));
    assert!(script.contains("--port"));
}

#[test]
fn zsh_completion_contains_subcommands() {
    let script = app().gen_completion("zsh").unwrap();
    assert!(script.contains("serve"));
    assert!(script.contains("config"));
}

#[test]
fn fish_completion_contains_subcommands() {
    let script = app().gen_completion("fish").unwrap();
    assert!(script.contains("serve"));
    assert!(script.contains("config"));
}

#[test]
fn unsupported_shell_returns_error() {
    let err = app().gen_completion("powershell").unwrap_err();
    assert!(matches!(
        err,
        wrcli::WrCliError::UnsupportedCompletionShell(_)
    ));
}

#[test]
fn bash_completion_ends_with_complete_builtin() {
    let script = app().gen_completion("bash").unwrap();
    assert!(
        script.trim_end().ends_with("complete -F _myapp myapp"),
        "malformed bash tail: {:?}",
        script.lines().last()
    );
}

#[test]
fn zsh_completion_has_single_compdef() {
    let script = app().gen_completion("zsh").unwrap();
    assert_eq!(script.matches("#compdef").count(), 1);
}

#[test]
fn zsh_completion_continues_argument_lines() {
    let script = app().gen_completion("zsh").unwrap();
    let specs: Vec<&str> = script
        .lines()
        .filter(|l| l.trim_start().starts_with('\''))
        .collect();
    assert!(!specs.is_empty());
    for line in &specs[..specs.len() - 1] {
        assert!(
            line.trim_end().ends_with('\\'),
            "missing continuation: {line:?}"
        );
    }
}

#[test]
fn fish_completion_includes_short_flag() {
    let script = app().gen_completion("fish").unwrap();
    assert!(script.contains("-s v"), "short flag missing: {script}");
}

#[test]
fn completion_excludes_hidden_entries() {
    let script = Command::new("myapp")
        .flag(Flag::new("secret", FlagValue::Bool(false), "secret").hidden())
        .subcommand(Command::new("hidden").hidden())
        .subcommand(Command::new("visible"))
        .gen_completion("bash")
        .unwrap();
    assert!(
        !script.contains("hidden"),
        "hidden command leaked: {script}"
    );
    assert!(!script.contains("--secret"), "hidden flag leaked: {script}");
    assert!(script.contains("visible"));
}

// ── Dynamic completion API ──────────────────────────────────────────────────────

#[test]
fn complete_suggests_subcommands() {
    let cmd = Command::new("myapp")
        .subcommand(Command::new("serve"))
        .subcommand(Command::new("config"));
    let mut c = cmd.complete(&["".to_owned()]);
    c.sort();
    assert_eq!(c, vec!["config", "help", "serve"]);
}

#[test]
fn complete_filters_subcommands_by_prefix() {
    let cmd = Command::new("myapp")
        .subcommand(Command::new("serve"))
        .subcommand(Command::new("search"))
        .subcommand(Command::new("config"));
    let mut c = cmd.complete(&["se".to_owned()]);
    c.sort();
    assert_eq!(c, vec!["search", "serve"]);
}

#[test]
fn complete_suggests_flags_by_prefix() {
    let cmd = Command::new("myapp")
        .flag(Flag::new("verbose", FlagValue::Bool(false), "verbose"))
        .flag(Flag::new("version", FlagValue::Bool(false), "version"));
    assert_eq!(cmd.complete(&["--verb".to_owned()]), vec!["--verbose"]);
}

#[test]
fn complete_walks_into_subcommand() {
    let cmd = Command::new("myapp").subcommand(Command::new("serve").flag(Flag::new(
        "port",
        FlagValue::Int(0),
        "port",
    )));
    assert_eq!(
        cmd.complete(&["serve".to_owned(), "--po".to_owned()]),
        vec!["--port"]
    );
}

#[test]
fn complete_skips_flag_values_when_walking() {
    let cmd = Command::new("myapp")
        .flag(Flag::new("name", FlagValue::String(String::new()), "name"))
        .subcommand(Command::new("serve"));
    assert_eq!(
        cmd.complete(&["--name".to_owned(), "value".to_owned(), "se".to_owned()]),
        vec!["serve"]
    );
}

#[test]
fn complete_uses_arg_candidates() {
    let cmd = Command::new("myapp").subcommand(
        Command::new("run").arg_candidates(|_| vec!["alpha".to_owned(), "beta".to_owned()]),
    );
    assert_eq!(
        cmd.complete(&["run".to_owned(), "a".to_owned()]),
        vec!["alpha"]
    );
}

#[test]
fn complete_hides_hidden_entries() {
    let cmd = Command::new("myapp")
        .subcommand(Command::new("visible"))
        .subcommand(Command::new("secret").hidden())
        .flag(Flag::new("shown", FlagValue::Bool(false), "shown"))
        .flag(Flag::new("skipped", FlagValue::Bool(false), "skipped").hidden());
    let mut subs = cmd.complete(&["".to_owned()]);
    subs.sort();
    assert_eq!(subs, vec!["help", "visible"]);
    assert_eq!(cmd.complete(&["--s".to_owned()]), vec!["--shown"]);
}

#[test]
fn completion_request_intercepts_marker() {
    let cmd = Command::new("myapp").subcommand(Command::new("serve"));
    let out = cmd.completion_request(vec!["__complete".to_owned(), "".to_owned()]);
    assert!(out.is_some());
    assert!(out.unwrap().contains(&"serve".to_owned()));
    assert!(cmd.completion_request(vec!["serve".to_owned()]).is_none());
}

#[cfg(unix)]
#[test]
fn completion_scripts_escape_single_quotes_in_usage() {
    let cmd = Command::new("myapp").flag(Flag::new(
        "x",
        FlagValue::Bool(false),
        "don't do [this]: now",
    ));
    let zsh = cmd.gen_completion("zsh").unwrap();
    assert!(
        zsh.contains("don'\\''t do \\[this\\]\\: now"),
        "zsh escaping wrong: {zsh}"
    );
    let fish = cmd.gen_completion("fish").unwrap();
    assert!(fish.contains("don\\'t do [this]: now"), "fish: {fish}");
}

#[test]
fn complete_after_double_dash_offers_no_flags() {
    let cmd = Command::new("myapp")
        .flag(Flag::new("port", FlagValue::Int(0), "port"))
        .subcommand(Command::new("serve"));
    let c = cmd.complete(&["serve".to_owned(), "--".to_owned(), "--po".to_owned()]);
    assert!(!c.iter().any(|s| s == "--port"), "got {c:?}");
}

#[test]
fn complete_skips_value_of_short_flag() {
    let cmd = Command::new("myapp")
        .flag(Flag::new("config", FlagValue::String(String::new()), "config").short('c'))
        .subcommand(Command::new("serve").subcommand(Command::new("inner")));
    let c = cmd.complete(&["-c".to_owned(), "serve".to_owned(), "".to_owned()]);
    assert!(c.contains(&"serve".to_owned()), "got {c:?}");
    assert!(
        !c.contains(&"inner".to_owned()),
        "descended into short-flag value: {c:?}"
    );
}

#[test]
fn static_completion_scopes_subcommand_flags() {
    let script = app().gen_completion("bash").unwrap();
    let root_line = script
        .lines()
        .find(|l| l.trim_start().starts_with("\"\") "))
        .expect("root branch missing");
    assert!(
        !root_line.contains("--port"),
        "root offers child flag: {root_line}"
    );
    let serve_line = script
        .lines()
        .find(|l| l.trim_start().starts_with("\"serve\") "))
        .expect("serve branch missing");
    assert!(
        serve_line.contains("--port"),
        "serve branch lacks its flag: {serve_line}"
    );
    let fish = app().gen_completion("fish").unwrap();
    assert!(fish.contains("__fish_seen_subcommand_from serve"));
}

#[cfg(unix)]
#[test]
fn bash_completion_script_runs_and_scopes_flags() {
    if std::process::Command::new("bash")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let script = app().gen_completion("bash").unwrap();
    let tmp = std::env::temp_dir().join(format!("wrcli_comp_{}.sh", std::process::id()));
    std::fs::write(&tmp, &script).unwrap();
    let run = |words: &[&str], cword: usize| -> String {
        let quoted: Vec<String> = words.iter().map(|w| format!("'{w}'")).collect();
        let line = format!(
            "source '{}'; COMP_WORDS=({}); COMP_CWORD={}; COMPREPLY=(); _myapp; printf '%s\\n' \"${{COMPREPLY[@]}}\"",
            tmp.display(),
            quoted.join(" "),
            cword
        );
        let out = std::process::Command::new("bash")
            .arg("-c")
            .arg(line)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "bash failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    let root = run(&["myapp", ""], 1);
    assert!(root.contains("serve"), "root: {root}");
    assert!(!root.contains("--port"), "root offers child flag: {root}");
    let serve = run(&["myapp", "serve", ""], 2);
    assert!(serve.contains("--port"), "serve: {serve}");
    assert!(
        !serve.contains("--verbose"),
        "serve offers root flag: {serve}"
    );
    let _ = std::fs::remove_file(&tmp);
}
