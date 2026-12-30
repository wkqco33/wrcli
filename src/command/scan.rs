//! Argument scanning and flag-group validation helpers for command dispatch.

use super::command::FlagGroup;
use crate::error::{Result, WrCliError};
use crate::flag::{FlagSet, FlagValue};
use crate::style::ColorChoice;

/// Whether the flag takes a value (i.e. is not a bool).
pub(crate) fn takes_value(default: &FlagValue) -> bool {
    !matches!(default, FlagValue::Bool(_))
}

/// Scan argv for `--no-color` / `--color=<when>`, honoring the `--` sentinel and flag values.
///
/// Help itself also decides on color, so apply this before flag parsing and subcommand routing.
pub(crate) fn scan_color_flags(args: &[String], flags: &FlagSet) -> Option<ColorChoice> {
    let mut choice = None;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            break;
        }
        if a == "--no-color" {
            choice = Some(ColorChoice::Never);
        } else if let Some(v) = a.strip_prefix("--color=") {
            choice = Some(parse_color_choice(v));
        } else if a == "--color"
            && let Some(v) = args.get(i + 1)
        {
            choice = Some(parse_color_choice(v));
            i += 1;
        } else if let Some(rest) = a.strip_prefix("--")
            && !rest.contains('=')
            && flags
                .get_flag(rest)
                .map(|f| takes_value(&f.default))
                .unwrap_or(false)
        {
            i += 1;
        }
        i += 1;
    }
    choice
}

/// Scan argv for `--help`/`-h` and `--version`/`-V`, honoring `--` and flag values.
pub(crate) fn scan_meta_flags(args: &[String], flags: &FlagSet) -> (bool, bool) {
    let (mut help, mut version) = (false, false);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            break;
        }
        if let Some(rest) = a.strip_prefix("--") {
            let (name, has_eq) = match rest.split_once('=') {
                Some((n, _)) => (n, true),
                None => (rest, false),
            };
            match name {
                "help" => help = true,
                "version" => version = true,
                _ => {}
            }
            let consumes_next = !has_eq
                && flags
                    .get_flag(name)
                    .map(|f| takes_value(&f.default))
                    .unwrap_or(false);
            i += if consumes_next { 2 } else { 1 };
            continue;
        }
        if a.starts_with('-') && a.len() > 1 {
            for c in a[1..].chars() {
                match c {
                    'h' => help = true,
                    'V' => version = true,
                    _ => {}
                }
            }
            let last = a[1..].chars().last().expect("non-empty short flag token");
            let consumes_next = flags
                .short_flag(last)
                .map(|f| takes_value(&f.default))
                .unwrap_or(false);
            i += if consumes_next { 2 } else { 1 };
            continue;
        }
        i += 1;
    }
    (help, version)
}

pub(super) fn parse_color_choice(value: &str) -> ColorChoice {
    match value.to_ascii_lowercase().as_str() {
        "always" => ColorChoice::Always,
        "never" => ColorChoice::Never,
        _ => ColorChoice::Auto,
    }
}

/// Validate the collected flag constraint groups against the leaf command's actual input.
///
/// Skip validation when none of the group's flags are registered in the leaf FlagSet
/// (e.g. when a parent local flag constraint was collected while running a subcommand).
pub(crate) fn validate_flag_groups(groups: &[FlagGroup], flags: &FlagSet) -> Result<()> {
    let registered = |names: &[String]| names.iter().any(|n| flags.get_flag(n).is_some());
    for group in groups {
        match group {
            FlagGroup::MutuallyExclusive(names) => {
                if !registered(names) {
                    continue;
                }
                let provided: Vec<String> =
                    names.iter().filter(|n| flags.is_set(n)).cloned().collect();
                if provided.len() > 1 {
                    return Err(WrCliError::MutuallyExclusiveFlags {
                        group: names.clone(),
                        provided,
                    });
                }
            }
            FlagGroup::RequiredTogether(names) => {
                if !registered(names) {
                    continue;
                }
                let provided = names.iter().filter(|n| flags.is_set(n)).count();
                if provided > 0 && provided < names.len() {
                    let missing: Vec<String> =
                        names.iter().filter(|n| !flags.is_set(n)).cloned().collect();
                    return Err(WrCliError::RequiredFlagsTogether {
                        group: names.clone(),
                        missing,
                    });
                }
            }
            FlagGroup::OneRequired(names) => {
                if !registered(names) {
                    continue;
                }
                if !names.iter().any(|n| flags.is_set(n)) {
                    return Err(WrCliError::OneFlagRequired {
                        group: names.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Find the index of the first token that can serve as a subcommand candidate or an
/// unrecognized positional argument.
///
/// Skip value tokens of value-consuming flags (`--name value`, `-c value`) without
/// actually calling `flags.parse()`, so a value that happens to equal a subcommand
/// name is not mistaken for a subcommand. On encountering the `--` sentinel, stop
/// searching for a candidate because everything after it is a literal positional arg.
pub(crate) fn find_positional_candidate(args: &[String], flags: &FlagSet) -> Option<usize> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            return None;
        }
        if let Some(rest) = a.strip_prefix("--") {
            let name = match rest.find('=') {
                Some(eq) => &rest[..eq],
                None => rest,
            };
            let consumes_next = !rest.contains('=')
                && flags
                    .get_flag(name)
                    .map(|f| takes_value(&f.default))
                    .unwrap_or(false);
            i += if consumes_next { 2 } else { 1 };
            continue;
        }
        if a.starts_with('-') && a.len() > 1 {
            let last = a[1..].chars().last().expect("non-empty short flag token");
            let consumes_next = flags
                .short_flag(last)
                .map(|f| takes_value(&f.default))
                .unwrap_or(false);
            i += if consumes_next { 2 } else { 1 };
            continue;
        }
        return Some(i);
    }
    None
}
