# AGENTS.md

Rust CLI framework library (inspired by cobra/viper). Read this before writing code.

Global rules (`~/.pi/agent/AGENTS.md`) apply. Two project-level overrides:

- This repo is **Rust** (global's preferred-language list does not cover it).
- User docs are **English-canonical** with `.ko.md` Korean translations (global's
  "docs in Korean" rule is overridden here). See `## Docs` below.

Everything else (language of agent-read docs, commits, verification discipline,
toolchain, security) follows the global rules and is not repeated here.

## Public API feature scope

- Command tree, aliases, persistent flags, lifecycle hooks, `--help`/`--version`.
- Hidden and `deprecated()` commands/flags; `mutually_exclusive`/`required_together`/`one_required` constraints.
- Edit-distance typo suggestions (`Did you mean`) for unregistered commands/flags, `suggest_for`.
- Parent local flags parsed before subcommands, `usage_args` hints, CSV (`comma_separated`) slice flags.
- Dynamic completion: `complete`, `completion_request` (`__complete`), `arg_candidates`.
- Exit codes: `WrCliError::is_usage_error()`/`exit_code()`, `Command::execute_or_exit()`.
- Typed flags: `Bool`, `String`, `Int`, `Float`, `StringVec`, `IntVec`.
- Positional argument validators: `range_args`, `valid_args`, etc.
- 5-layer config precedence: default → config file → env → CLI flag → explicit `set`.
- `set`, `is_set`, `register_alias`, `set_key_delimiter`, `set_env_key_replacer`, `allow_empty_env`.
- Typed getters: `get_string`, `get_int`/`get_int64`, `get_uint`, `get_bool`, `get_float`, `get_string_vec`/`get_string_slice`, `get_duration`, `get_time`, `get_size_in_bytes`.
- Enumeration/subtree: `all_keys`, `all_settings`, `get_string_map`/`get_string_map_string`/`get_string_map_string_slice`, `sub`.
- Runtime read/merge: `read_config`, `merge_in_config`, `merge_config_map`.
- Config write: `write_config_as`, `safe_write_config_as`.
- Deserialization (`serde` feature): `unmarshal`, `unmarshal_key`.
- Config watching: `on_config_change`, `watch_config`, `ConfigWatcher` (polling-based).
- Formats: TOML/JSON (default); YAML/INI/dotenv/Java properties (features).
- Config discovery and format inference via `set_config_file`, `set_config_name`, paths, `automatic_env`.
- Config → flag fallback for flags not given on the command line.
- Shell completion generation via `gen_completion` (bash, zsh, fish).
- Terminal styling/rendering: `Color`, `Style`, `Text`, `Table`, `Panel`, `Rule`, `Tree`, `Progress`.

### clig.dev coverage (0.4.0)

- Built-in `help` subcommand (`app help`, `app help sub [subsub]`); disabled if the user registers `help`.
- Help examples/support/doc links: `example`, `support_url`, `docs_url` (`{command}` substitution, inherited by children).
- Runner-less commands: subcommand-only parents show help and exit 0; leaves opt in via `help_on_missing_runner()`.
- Standard flags `standard_flags()`: `-q`/`-f`/`--no-input`/`--no-color`/`--plain`/`--json`/`--color`/`--confirm`.
- Output formats: `OutputFormat`, `CommandContext::output_format`/`is_quiet`/`is_force`/`no_input`/`is_plain`/`is_json`, `Table::render_plain()`.
- Interactive input: `CommandContext::confirm`/`confirm_severe`/`prompt_password`/`is_interactive`, errors `InteractiveInputRequired`/`ConfirmationFailed`.
- Sensitive flags `Flag::sensitive()`, optional-value flags `Flag::optional_value()` (`none` = no value).
- `wrcli::io`: `open_reader`/`open_writer`/`read_to_string` — `-` is stdin/stdout.
- Color policy: `ColorChoice`, `set_color_choice`/`color_choice`/`reset_color_choice`, `set_no_color_env`, `ColorEnv`/`should_use_color`, `stdout_is_terminal`/`stdin_is_terminal`, `FORCE_COLOR`/`NO_COLOR`/`TERM=dumb`/`*_NO_COLOR`.
- Pager `style::pager::page`; non-TTY safe `Progress::draw()`/`finish()`.
- `signal` feature: `Command::interrupt_message`, `wrcli::signal` (Ctrl-C → message + exit code 130).
- `Command::bug_report_url`.

When changing or documenting a feature, update the implementation plus the relevant
integration tests and `README.md`/`docs/GUIDE.md`/`docs/STYLE.md` (each `.ko.md` pair)
and `CHANGELOG.md` (`CHANGELOG.ko.md`).

## Non-negotiable workflow: TDD

Every code change follows **Red → Green → Refactor**. Do not write implementation before a
failing test exists.

1. **RED** — write the test, run `cargo test`, confirm it fails.
2. **GREEN** — minimal implementation to pass.
3. **REFACTOR** — remove duplication, improve names/structure; keep tests green.

### Test locations

| Level | Location | Purpose |
| --- | --- | --- |
| Unit | `src/<mod>/...` `#[cfg(test)]` | Internal logic of one module |
| Integration | `tests/*.rs` | Library-level behavior via public API (`Command`, `Config`, `Flag`) |
| Binary | `tests/binary.rs` | Real process behavior via `assert_cmd` + `predicates` |

Prefer **integration tests** under `tests/` for user-facing features, grouped by domain:
`flags.rs`, `args.rs`, `config.rs`, `errors.rs`, `lifecycle.rs`, `subcommand.rs`,
`completion.rs`, `help.rs`, `interactive.rs`, `io.rs`, `sensitive.rs`, `standard_flags.rs`,
`style_*.rs`, `signal.rs`.

`signal.rs` is gated by `#![cfg(all(unix, feature = "signal"))]`; `tests/binary.rs` checks
stdout/stderr/exit code of a real process.

### Test helpers (`tests/common/mod.rs`)

Reuse instead of writing your own:

- `args("--name Alice")` — split on whitespace into `Vec<String>`.
- `EnvGuard::set("KEY", "val")` — sets an env var, restores on drop. **Always** use for env tests (global mutex, parallel-safe).
- `tempdir()` / `TempDir` — auto-deleted temp dir for config file tests.

Keep env-dependent tests parallel-safe. `EnvGuard` holds its process-wide lock for its
lifetime, so create it before running config code; never call `set_var`/`remove_var`
directly in tests.

### Capturing callback values

Callbacks receive `&CommandContext`; capture via `Arc<Mutex<_>>`:

```rust
let out = Arc::new(Mutex::new(String::new()));
let out2 = out.clone();
Command::new("app")
    .flag(Flag::new("name", FlagValue::String(String::new()), "name"))
    .on_run(move |ctx| *out2.lock().unwrap() = ctx.flags.get_string("name").unwrap().to_owned())
    .execute_with(args("--name Alice"))
    .unwrap();
assert_eq!(*out.lock().unwrap(), "Alice");
```

### Error tests

Assert the exact `WrCliError` variant with `matches!`:

```rust
let err = Command::new("app")
    .flag(Flag::new("name", FlagValue::String(String::new()), "name").required())
    .on_run(|_| {})
    .execute_with(args(""))
    .unwrap_err();
assert!(matches!(err, WrCliError::MissingRequiredFlag(n) if n == "name"));
```

Use `#[should_panic(expected = "...")]` for invalid builder usage (duplicate registration).

## Verification (required before completion)

No `Taskfile.yml` here; the declared gates are:

```sh
cargo test --all-features
cargo clippy --all-features --all-targets -- -D warnings
cargo fmt -- --check
```

All three must pass. Narrowed runs for iterating:

```sh
cargo test                            # default features
cargo test --no-default-features      # no config format backends
cargo test --test help                # help subcommand / examples / support links
cargo test --test interactive         # confirmation prompt non-TTY paths
cargo test --test flags               # one integration file
cargo test --test completion          # completion API
cargo test --test style_progress      # one styling integration file
cargo test -- --test-threads=1        # only to diagnose unrelated global-state races
```

Narrowed runs do not replace the three required gates.

## Logging

- Use the `log` crate facade (`debug`/`trace` for routing, parsing, config discovery; `warn` only
  for degraded background states such as watcher read/reload failures). Never log at `error` from
  the library, and never install a logger here.
- Libraries return `WrCliError`; do not both log and return the same error. Binaries log/print at
  the boundary (`execute_or_exit`).
- Never log secret or sensitive flag/config values (sensitive flag values are redacted in errors).

## Rules

- **Builder pattern**: methods consume `self` and return `Self` (`Command::new("x").flag(...).on_run(...)`).
- **Errors**: use `WrCliError` directly; new variants go at the end (`#[non_exhaustive]`). Wrap user errors with `WrCliError::user(e)` or `on_run_e`.
- **Config precedence** (low→high): default → config file → env → CLI flag (explicit only) → explicit `set`.
- **Aliases/delimiters**: link key aliases with `register_alias`; change nested key delimiter with `set_key_delimiter`.
- **Env details**: `set_env_key_replacer` customizes env names; `allow_empty_env` controls empty values (default: empty values are used).
- **Persistent flags**: registered via `Command::persistent_flag()`, propagated to subcommands; inherited flags appear under `Global Flags:` in help.
- **Flag `is_set`**: `true` only for flags given in argv. Values seeded from config are `false` and excluded from Config flag-layer binding.
- **Dotted keys**: config supports `"server.port"`; env vars replace `.`/`-` with `_` and uppercase.
- **Config discovery**: explicit `set_config_file` wins; otherwise search the configured name/paths and supported extensions. Do not make a missing optional file fatal (existing API behavior).
- **Completion**: bash, zsh, fish only, unless you add a new generator plus the matching `WrCliError::UnsupportedCompletionShell` behavior.
- **Styling**: use `stdout_is_styled()`/`stderr_is_styled()`, respect `NO_COLOR`. Width-sensitive rendering uses `display_width()` to keep CJK alignment.
- **Feature-gated code**: config format backends (`toml-config`, `json-config`, `yaml-config`, `ini-config`, `dotenv-config`, `properties-config`) and `serde` deserialization must be wrapped in `#[cfg(feature = ...)]` and tested with `--all-features`.
- **No comments in code unless requested.** Public API docs (`///`) are welcome.

### clig.dev CLI UX rules (mandatory)

Violations are review blockers. Reuse the existing decision logic; do not reimplement it.

- **Streams**: primary output on stdout; logs/warnings/info/errors on stderr. `style::print_warning`/`print_info` also use stderr.
- **Color**: all color decisions go through `style::should_use_color`/`ColorEnv`. Precedence: global override (`--no-color`, `--color=<when>`) → `FORCE_COLOR` → `NO_COLOR` (only when non-empty) → `TERM=dumb` → app-specific `*_NO_COLOR` → TTY. New renderers use `stdout_is_styled()`/`stderr_is_styled()`; color-independent TTY checks use `stdout_is_terminal()`/`stdin_is_terminal()`.
- **Non-TTY safety**: no animation (`\r`) or pager in pipes/CI (`Progress::draw()`/`finish()`, `style::pager::page` implement this).
- **Interactive input**: before prompting, check `stdin_is_terminal()` and `--no-input`; in non-TTY never hang — return `InteractiveInputRequired` and suggest the equivalent flag. Dangerous actions use `confirm()`/`confirm_severe()` and always provide a `--force`/`--confirm=<name>` script path. Passwords use `prompt_password()` (echo off); never bypass the no-echo path.
- **Help contract**: do not change the meaning of `-h`/`--help` (help wins at any argv position). Examples go after Usage. Help goes to stdout, usage errors to stderr.
- **Runner-less commands**: parents with subcommands keep showing help + exit 0. `CommandHasNoRunner` is only for leaves with neither subcommands nor a runner.
- **Standard flags**: do not reuse conventional names (`-q/--quiet`, `-f/--force`, `--json`, `--plain`, `--no-input`, `--no-color`, `-o/--output`, `-n/--dry-run`) with a different meaning. Register bundles with `standard_flags()`.
- **Machine-readable output**: human output must be bypassable via `--plain` (`Table::render_plain()`, one line/record) and `--json`; validate the two as mutually exclusive.
- **Secrets**: never expose secret values in help defaults, error messages, or logs. Flag-received secrets use `Flag::sensitive()`; prefer file/stdin input.
- **Exit codes**: usage error 2, otherwise 1 — `WrCliError::exit_code()` is the reference. New error variants update `is_usage_error()`.
- **Backward compatibility**: never remove or change existing flags/subcommands/output formats. Deprecate with `deprecated()` first. Never implicitly accept subcommand prefix abbreviations (exact match only).
- **Signals**: `signal` feature code uses only async-signal-safe calls (`libc::write`, `libc::_exit`); no clean-up work in the handler.

## Docs

User-facing docs are **English-canonical** (crates.io/docs.rs readers are mostly
non-Korean). Korean versions are separate `.ko.md` files.

| English (canonical) | Korean | Purpose |
| --- | --- | --- |
| `README.md` | `README.ko.md` | Repo root / crates.io (`Cargo.toml` `readme`) |
| `docs/GUIDE.md` | `docs/GUIDE.ko.md` | Detailed usage reference |
| `docs/STYLE.md` | `docs/STYLE.ko.md` | Terminal styling guide |
| `CHANGELOG.md` | `CHANGELOG.ko.md` | Per-release history (Keep a Changelog) |

- Keep the language-switch line at the top of each doc (`[English](X.md) | [한국어](X.ko.md)`).
- **Always update both files of a pair**; never leave `.ko.md` stale.
- Link direction: English docs link `.md`, Korean docs link `.ko.md`.
- `AGENTS.md` is repo-internal (English, agent-read) and excluded from the published package (`Cargo.toml` `exclude`).
- Design/guide docs live in `docs/`; cross-links stay repo-root-relative.
- Add user-visible changes to the `Unreleased` section of both `CHANGELOG.md` and `CHANGELOG.ko.md`.
