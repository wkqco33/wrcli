//! Completion script generation for bash/zsh/fish.

use super::Command;
use super::dispatch::takes_value;
use crate::error::Result;

/// Whether to include the built-in `help` subcommand in the list.
///
/// It is not added when the user has registered `help` themselves or there are no
/// subcommands to show.
fn builtin_help_available(cmd: &Command) -> bool {
    cmd.find_subcommand("help").is_none() && cmd.subcommands.iter().any(|c| !c.hidden)
}

/// Collect the command tree as `(space-separated path, command)`; the root has an empty path.
fn collect_command_tree<'a>(cmd: &'a Command, prefix: &str, out: &mut Vec<(String, &'a Command)>) {
    out.push((prefix.to_owned(), cmd));
    for sub in &cmd.subcommands {
        if sub.hidden {
            continue;
        }
        let path = if prefix.is_empty() {
            sub.name.clone()
        } else {
            format!("{prefix} {}", sub.name)
        };
        collect_command_tree(sub, &path, out);
    }
}

/// `(parent path, subcommand name, resulting path)` transitions for nested command routing.
fn path_transitions(tree: &[(String, &Command)]) -> Vec<(String, String, String)> {
    tree.iter()
        .filter(|(p, _)| !p.is_empty())
        .map(|(p, _)| match p.rsplit_once(' ') {
            Some((parent, name)) => (parent.to_owned(), name.to_owned(), p.clone()),
            None => (String::new(), p.clone(), p.clone()),
        })
        .collect()
}

/// Escape a description for a zsh `_arguments` spec (single quotes plus spec metacharacters).
fn zsh_quote(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\'' => out.push_str("'\\''"),
            '[' | ']' | ':' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// Escape a description for a fish single-quoted literal.
fn fish_quote(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\'', "\\'")
}

/// Completion words for one command: direct subcommands, own flags, and meta flags.
fn completion_words(cmd: &Command) -> Vec<String> {
    let mut words: Vec<String> = cmd
        .subcommands
        .iter()
        .filter(|c| !c.hidden)
        .map(|c| c.name.clone())
        .collect();
    if builtin_help_available(cmd) {
        words.push("help".to_owned());
    }
    for flag in cmd.flags.flags_iter() {
        if flag.hidden {
            continue;
        }
        if let Some(short) = flag.short {
            words.push(format!("-{short}"));
        }
        words.push(format!("--{}", flag.name));
    }
    words.push("--help".to_owned());
    if cmd.version.is_some() {
        words.push("--version".to_owned());
    }
    words
}

fn shell_bash(cmd: &Command, out: &mut String) {
    use std::fmt::Write as _;

    let name = cmd.name.as_str();
    let _ = writeln!(
        out,
        "#!/usr/bin/env bash\n# bash completion for {name}\n\n_{name}() {{"
    );
    out.push_str(
        "  local cur path i\n  COMPREPLY=()\n  cur=\"${COMP_WORDS[COMP_CWORD]}\"\n  path=\"\"\n",
    );

    let mut tree = Vec::new();
    collect_command_tree(cmd, "", &mut tree);
    let transitions = path_transitions(&tree);
    if !transitions.is_empty() {
        out.push_str(
            "  for ((i=1; i<COMP_CWORD; i++)); do\n    case \"$path|${COMP_WORDS[i]}\" in\n",
        );
        for (parent, sub, target) in &transitions {
            let _ = writeln!(out, "      \"{parent}|{sub}\") path=\"{target}\" ;;");
        }
        out.push_str("    esac\n  done\n");
    }

    out.push_str("  case \"$path\" in\n");
    for (path, node) in tree.iter().filter(|(p, _)| !p.is_empty()) {
        let words = completion_words(node).join(" ");
        let _ = writeln!(
            out,
            "    \"{path}\") COMPREPLY=( $(compgen -W \"{words}\" -- \"$cur\") ) ;;"
        );
    }
    let root_words = completion_words(cmd).join(" ");
    let _ = writeln!(
        out,
        "    \"\") COMPREPLY=( $(compgen -W \"{root_words}\" -- \"$cur\") ) ;;"
    );
    out.push_str("  esac\n  return 0\n}\n");
    let _ = writeln!(out, "complete -F _{name} {name}");
}

/// Build zsh `_arguments` specs for one command: subcommands and own flags.
fn zsh_specs(cmd: &Command) -> Vec<String> {
    let mut specs: Vec<String> = cmd
        .subcommands
        .iter()
        .filter(|c| !c.hidden)
        .map(|c| format!("{}: :{}", c.name, c.name))
        .collect();
    if builtin_help_available(cmd) {
        specs.push("help: :help".to_owned());
    }
    for flag in cmd.flags.flags_iter() {
        if flag.hidden {
            continue;
        }
        let usage = zsh_quote(&flag.usage);
        if let Some(short) = flag.short {
            specs.push(format!("-{short}[{usage}]"));
        }
        specs.push(format!("--{}[{}]", flag.name, usage));
    }
    specs.push("--help[Show help]".to_owned());
    specs
}

fn shell_zsh(cmd: &Command, out: &mut String) {
    use std::fmt::Write as _;

    let name = cmd.name.as_str();
    let _ = writeln!(out, "#compdef {name}\n# zsh completion for {name}\n");
    let _ = writeln!(out, "_{name}() {{");
    let mut tree = Vec::new();
    collect_command_tree(cmd, "", &mut tree);
    let transitions = path_transitions(&tree);
    if !transitions.is_empty() {
        out.push_str("  local path=\"\"\n  local w\n  for w in \"${words[@]:1}\"; do\n    case \"$path|$w\" in\n");
        for (parent, sub, target) in &transitions {
            let _ = writeln!(out, "      \"{parent}|{sub}\") path=\"{target}\" ;;");
        }
        out.push_str("    esac\n  done\n");
    }
    out.push_str("  local -a opts\n  case \"$path\" in\n");

    for (path, node) in tree.iter().filter(|(p, _)| !p.is_empty()) {
        let specs = zsh_specs(node);
        let _ = writeln!(out, "    \"{path}\")");
        let _ = writeln!(
            out,
            "      opts=( {} )",
            specs
                .iter()
                .map(|s| format!("'{s}'"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        out.push_str("      _arguments $opts\n      ;;\n");
    }

    out.push_str("    *)\n      _arguments \\\n");
    let specs = zsh_specs(cmd);
    let last = specs.len() - 1;
    for (i, spec) in specs.iter().enumerate() {
        if i == last {
            let _ = writeln!(out, "        '{spec}'");
        } else {
            let _ = writeln!(out, "        '{spec}' \\");
        }
    }
    out.push_str("      ;;\n  esac\n}\n");
    let _ = writeln!(out, "_{name} \"$@\"");
}

/// fish condition matching a command path.
fn fish_path_condition(tree: &[(String, &Command)], path: &str) -> String {
    let node = tree.iter().find(|(p, _)| p == path).map(|(_, node)| *node);
    let children: Vec<&str> = node
        .map(|n| {
            n.subcommands
                .iter()
                .filter(|c| !c.hidden)
                .map(|c| c.name.as_str())
                .collect()
        })
        .unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    for seg in path.split_whitespace() {
        parts.push(format!("__fish_seen_subcommand_from {seg}"));
    }
    if !children.is_empty() {
        parts.push(format!(
            "not __fish_seen_subcommand_from {}",
            children.join(" ")
        ));
    }
    if parts.is_empty() {
        "true".to_owned()
    } else {
        parts.join("; and ")
    }
}

fn shell_fish(cmd: &Command, out: &mut String) {
    use std::fmt::Write as _;

    let name = cmd.name.as_str();
    let _ = writeln!(out, "# fish completion for {name}\n");
    let mut tree = Vec::new();
    collect_command_tree(cmd, "", &mut tree);

    for (path, node) in &tree {
        let cond = fish_path_condition(&tree, path);
        for sub in node.subcommands.iter().filter(|c| !c.hidden) {
            let _ = writeln!(
                out,
                "complete -c {name} -n '{cond}' -a {} -d 'subcommand'",
                sub.name
            );
        }
        if builtin_help_available(node) {
            let _ = writeln!(out, "complete -c {name} -n '{cond}' -a help -d 'Show help'");
        }
        for flag in node.flags.flags_iter() {
            if flag.hidden {
                continue;
            }
            let short = flag.short.map(|c| format!("-s {c} ")).unwrap_or_default();
            let _ = writeln!(
                out,
                "complete -c {name} -f -n '{cond}' {short}-l {flag} -d '{usage}'",
                flag = flag.name,
                usage = fish_quote(&flag.usage),
            );
        }
        let _ = writeln!(
            out,
            "complete -c {name} -f -n '{cond}' -l help -d 'Show help'"
        );
    }
}

impl Command {
    /// Generate a completion script for the given shell: `"bash"`, `"zsh"`, or `"fish"`.
    pub fn gen_completion(&self, shell: &str) -> Result<String> {
        let mut out = String::new();
        match shell {
            "bash" => shell_bash(self, &mut out),
            "zsh" => shell_zsh(self, &mut out),
            "fish" => shell_fish(self, &mut out),
            other => {
                return Err(crate::WrCliError::UnsupportedCompletionShell(
                    other.to_owned(),
                ));
            }
        }
        Ok(out)
    }

    /// Compute dynamic completion candidates for the token currently being typed.
    ///
    /// `args` are the arguments after the program name, and the last element is the token
    /// being completed.
    /// Descends into subcommands and returns flag/subcommand/`arg_candidates` candidates.
    pub fn complete(&self, args: &[String]) -> Vec<String> {
        let current = args.last().cloned().unwrap_or_default();
        let prior = &args[..args.len().saturating_sub(1)];

        let mut cmd = self;
        let mut positional: Vec<String> = Vec::new();
        let mut after_double_dash = false;
        let mut i = 0;
        while i < prior.len() {
            let tok = &prior[i];
            if tok == "--" {
                after_double_dash = true;
                positional.extend(prior[i + 1..].iter().cloned());
                break;
            }
            if let Some(rest) = tok.strip_prefix("--") {
                let (name, has_eq) = match rest.split_once('=') {
                    Some((n, _)) => (n, true),
                    None => (rest, false),
                };
                let consumes_next = !has_eq
                    && cmd
                        .flags
                        .get_flag(name)
                        .map(|f| takes_value(&f.default))
                        .unwrap_or(false);
                i += if consumes_next { 2 } else { 1 };
                continue;
            }
            if tok.starts_with('-') && tok.len() > 1 {
                let last = tok[1..].chars().last().expect("non-empty short flag token");
                let consumes_next = cmd
                    .flags
                    .short_flag(last)
                    .map(|f| takes_value(&f.default))
                    .unwrap_or(false);
                i += if consumes_next { 2 } else { 1 };
                continue;
            }
            if let Some(sub) = cmd
                .subcommands
                .iter()
                .find(|c| !c.hidden && (c.name == *tok || c.aliases.iter().any(|a| a == tok)))
            {
                cmd = sub;
                positional.clear();
                i += 1;
                continue;
            }
            positional.push(tok.clone());
            i += 1;
        }

        if after_double_dash {
            let mut out: Vec<String> = positional.clone();
            if let Some(f) = &cmd.arg_candidates {
                out.extend(f(&positional));
            }
            out.retain(|c| c.starts_with(&current));
            return out;
        }

        if let Some(prefix) = current.strip_prefix("--") {
            let mut out: Vec<String> = cmd
                .flags
                .flags_iter()
                .filter(|f| !f.hidden && f.name.starts_with(prefix))
                .map(|f| format!("--{}", f.name))
                .collect();
            if "help".starts_with(prefix) {
                out.push("--help".to_owned());
            }
            if cmd.version.is_some() && "version".starts_with(prefix) {
                out.push("--version".to_owned());
            }
            return out;
        }

        if let Some(prefix) = current.strip_prefix('-') {
            let first = prefix.chars().next();
            let mut out: Vec<String> = cmd
                .flags
                .flags_iter()
                .filter(|f| !f.hidden)
                .filter_map(|f| f.short.map(|c| (c, format!("-{c}"))))
                .filter(|(c, _)| first.map(|p| *c == p).unwrap_or(true))
                .map(|(_, s)| s)
                .collect();
            if first.map(|p| p == 'h').unwrap_or(true) {
                out.push("-h".to_owned());
            }
            if cmd.version.is_some() && first.map(|p| p == 'V').unwrap_or(true) {
                out.push("-V".to_owned());
            }
            return out;
        }

        let mut out: Vec<String> = cmd
            .subcommands
            .iter()
            .filter(|c| !c.hidden)
            .map(|c| c.name.clone())
            .collect();
        if std::ptr::eq(cmd, self) && builtin_help_available(cmd) {
            out.push("help".to_owned());
        }
        if let Some(f) = &cmd.arg_candidates {
            out.extend(f(&positional));
        }
        out.retain(|c| c.starts_with(&current));
        out
    }

    /// Return candidates if this is a `__complete` protocol request.
    ///
    /// `args` are the arguments after the program name. Returns `None` if the first token is not `__complete`.
    ///
    /// ```no_run
    /// # use wrcli::Command;
    /// let cmd = Command::new("myapp").subcommand(Command::new("serve"));
    /// let args: Vec<String> = std::env::args().skip(1).collect();
    /// if let Some(candidates) = cmd.completion_request(args) {
    ///     for c in candidates { println!("{}", c); }
    ///     return;
    /// }
    /// cmd.execute().unwrap();
    /// ```
    pub fn completion_request(&self, args: Vec<String>) -> Option<Vec<String>> {
        if args.first().map(String::as_str) != Some("__complete") {
            return None;
        }
        let rest = &args[1..];
        let words = if rest.is_empty() {
            vec![String::new()]
        } else {
            rest.to_vec()
        };
        Some(self.complete(&words))
    }
}
