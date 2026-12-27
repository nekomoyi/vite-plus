#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{ffi::OsStr, path::PathBuf};

use clap::{Arg, Command, ValueHint};
use clap_complete::{ArgValueCompleter, CompletionCandidate};
use vp_cli_help::completion_args::{exec_completion_command, run_fallback_command};
use vp_shared::completion_metadata::{CommandOwnership, CompletionProvider};

use super::{request::Request, tasks, vitest};
use crate::{cli, js_executor::JsExecutor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CandidateKind {
    Command,
    Option,
    Directory,
    File,
    Value,
}

#[derive(Debug)]
pub(super) struct Candidate {
    pub value: String,
    pub description: Option<String>,
    pub kind: CandidateKind,
}

#[derive(Debug)]
pub(super) enum PathMode {
    Any,
    DirsOnly,
}

#[derive(Debug)]
pub(super) struct PathRequest {
    pub mode: PathMode,
    pub flag_prefix: String,
}

#[derive(Default)]
pub(super) struct Response {
    pub candidates: Vec<Candidate>,
    pub path_request: Option<PathRequest>,
    pub no_space: bool,
    pub keep_order: bool,
    pub effective_cwd: Option<PathBuf>,
}

impl Response {
    fn paths(&mut self, mode: PathMode, flag_prefix: &str) {
        if self.effective_cwd.is_some() {
            self.path_request = Some(PathRequest { mode, flag_prefix: flag_prefix.into() });
        }
    }
}

fn candidate_kind(candidate: &CompletionCandidate) -> CandidateKind {
    match candidate.get_id().map(String::as_str) {
        Some(id) if id.starts_with("command::") => CandidateKind::Command,
        Some(id) if id.starts_with("arg::") => CandidateKind::Option,
        _ => CandidateKind::Value,
    }
}

// Let Clap select the pending argument (including attached values). A marker
// carries the prefix Clap adds back, without enumerating paths before the
// shell has a chance to handle them natively.
fn provider(id: &'static str) -> ArgValueCompleter {
    ArgValueCompleter::new(move |_: &OsStr| vec![CompletionCandidate::new("").id(Some(id.into()))])
}

fn path_hints(cmd: Command) -> Command {
    cmd.mut_args(|arg| match arg.get_value_hint() {
        _ if arg.get::<CompletionProvider>() == Some(&CompletionProvider::Tasks) => {
            arg.add(provider("vp::tasks"))
        }
        ValueHint::DirPath => arg.add(provider("vp::dirs")),
        ValueHint::FilePath | ValueHint::AnyPath => arg.add(provider("vp::paths")),
        _ => arg,
    })
    .mut_subcommands(path_hints)
}

// clap_complete keeps interpreting flags after a trailing positional, even
// when they belong to the child process. Parse only the completed words.
fn forwarding(cmd: &Command, words: &[String]) -> bool {
    let target = match cmd.get_name() {
        "run" => "task",
        "exec" => "bin",
        _ => return false,
    };
    cmd.clone()
        .ignore_errors(true)
        .try_get_matches_from(words)
        .is_ok_and(|matches| matches.contains_id(target))
}

fn command(request: &Request) -> Command {
    let mut root = cli::raw_command_for_completion()
        .subcommand(
            Command::new("doc")
                .hide(true)
                .disable_help_flag(true)
                .add(CommandOwnership::ExternalTool),
        )
        .mut_subcommand("run", |_| run_fallback_command().add(CommandOwnership::Delegated))
        .mut_subcommand("exec", |_| exec_completion_command().add(CommandOwnership::Delegated));
    if request.local_bin {
        let local = root
            .get_subcommands()
            .filter(|cmd| cmd.get::<CommandOwnership>() != Some(&CommandOwnership::GlobalOnly));
        root = Command::new("vp")
            .disable_help_subcommand(true)
            .args(root.get_arguments().cloned())
            .subcommands(local.cloned());
    } else {
        let pm = root.find_subcommand("pm").unwrap();
        let list = pm.find_subcommand("list").unwrap().clone();
        let rebuild = pm.find_subcommand("rebuild").unwrap().clone();
        root = root
            .subcommand(list)
            .subcommand(rebuild)
            .subcommand(Command::new("node").about("Run Node.js").disable_help_flag(true));
    }
    let names = root
        .get_subcommands()
        .filter(|cmd| !cmd.is_hide_set())
        .map(|cmd| clap::builder::PossibleValue::new(cmd.get_name().to_owned()))
        .collect::<Vec<_>>();
    root =
        root.subcommand(Command::new("help").about("Show command help").arg(
            Arg::new("command").value_parser(clap::builder::PossibleValuesParser::new(names)),
        ));
    if request.words[1] == "test"
        && request.words.len() > 2
        && let Some(cwd) = request.cwd.get()
        && let Ok(scripts) = JsExecutor::new(None).resolve_project_scripts_dir(cwd)
    {
        root = vitest::with_test_completion(root, &request.words, cwd.as_path(), scripts.as_path());
    }
    // The launcher advertises ls at the top level. Keep pm ls parseable.
    root = root.mut_subcommand("pm", |pm| {
        pm.mut_subcommand("list", |list| list.alias(None::<&str>).alias("ls"))
    });
    path_hints(root)
}

pub(super) fn complete(request: &Request) -> Response {
    let mut response = Response {
        effective_cwd: request.cwd.get().map(|cwd| cwd.as_path().to_owned()),
        ..Response::default()
    };
    if let Some(prefix) = request.chdir_prefix {
        response.paths(PathMode::DirsOnly, prefix);
        return response;
    }
    let mut root = command(request);
    let words = &request.words;
    let prefix = request.current();
    if words.len() > 2
        && let Some(cmd) = root.find_subcommand(&words[1])
    {
        if cmd.get_name() == "node"
            || forwarding(cmd, &words[1..words.len() - 1])
            || (cmd.get::<CommandOwnership>() == Some(&CommandOwnership::ExternalTool)
                && !prefix.starts_with('-'))
        {
            response.paths(PathMode::Any, "");
            return response;
        }
    }
    let results = clap_complete::engine::complete(
        &mut root,
        words.iter().map(Into::into).collect(),
        words.len() - 1,
        None,
    )
    .unwrap_or_default();
    let mut parent = &root;
    for word in &words[1..words.len() - 1] {
        if let Some(child) = parent.find_subcommand(word) {
            parent = child;
        }
    }
    for result in results {
        if result.is_hide_set() {
            continue;
        }
        let value = result.get_value().to_string_lossy();
        let description =
            result.get_help().and_then(|h| h.to_string().lines().next().map(str::to_owned));
        match result.get_id().map(String::as_str) {
            Some("vp::tasks") => {
                if !prefix.starts_with('-')
                    && let Some(cwd) = request.cwd.get()
                {
                    response.candidates.extend(tasks::candidates(cwd, prefix));
                    response.keep_order = true;
                }
            }
            Some(id @ ("vp::paths" | "vp::dirs")) => {
                if !value.is_empty() || !prefix.starts_with('-') {
                    let mode = if id == "vp::dirs" { PathMode::DirsOnly } else { PathMode::Any };
                    response.paths(mode, &value);
                }
            }
            _ if candidate_kind(&result) == CandidateKind::Command => {
                // clap_complete deduplicates by command ID *after* sorting aliases.
                // Recover the spelling(s) we actually want from the selected command.
                if let Some(cmd) = parent.find_subcommand(value.as_ref()) {
                    for name in command_names(cmd, prefix) {
                        response.candidates.push(Candidate {
                            value: name.into(),
                            description: description.clone(),
                            kind: CandidateKind::Command,
                        });
                    }
                }
            }
            _ => response.candidates.push(Candidate {
                value: value.into_owned(),
                description,
                kind: candidate_kind(&result),
            }),
        }
    }
    // Do not bury commands, tasks, values, or paths under `--` options unless
    // the user started typing an option. Keep options when nothing else exists.
    if !prefix.starts_with('-')
        && (response.path_request.is_some()
            || response.candidates.iter().any(|c| c.kind != CandidateKind::Option))
    {
        response.candidates.retain(|c| c.kind != CandidateKind::Option);
    }
    response
}

fn command_names<'a>(cmd: &'a Command, prefix: &'a str) -> impl Iterator<Item = &'a str> {
    let canonical = cmd.get_name();
    let matches = canonical.starts_with(prefix);
    std::iter::once(canonical)
        .filter(move |_| matches)
        .chain(cmd.get_visible_aliases().filter(move |alias| !matches && alias.starts_with(prefix)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(words: &[&str]) -> Vec<String> {
        values_in(vt_path::current_dir().unwrap(), words)
    }

    fn values_in(cwd: vt_path::AbsolutePathBuf, words: &[&str]) -> Vec<String> {
        let req = Request::new(words.iter().map(|w| (*w).into()).collect(), words.len() - 1, cwd)
            .unwrap();
        complete(&req).candidates.into_iter().map(|c| c.value).collect()
    }

    #[test]
    fn clap_path_hints_preserve_attached_prefixes() {
        for (hint, id) in [
            (ValueHint::DirPath, "vp::dirs"),
            (ValueHint::FilePath, "vp::paths"),
            (ValueHint::AnyPath, "vp::paths"),
        ] {
            let mut cmd =
                path_hints(Command::new("vp").arg(Arg::new("file").long("file").value_hint(hint)));
            let results = clap_complete::engine::complete(
                &mut cmd,
                vec!["vp".into(), "--file=unlisted".into()],
                1,
                None,
            )
            .unwrap();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].get_id().unwrap(), id);
            assert_eq!(results[0].get_value(), "--file=");
        }
    }

    #[test]
    fn clap_complete_id_contract() {
        let mut cmd = cli::raw_command_for_completion();
        for (word, expected) in [("bui", "command::build"), ("--ver", "arg::version")] {
            let candidates =
                clap_complete::engine::complete(&mut cmd, vec!["vp".into(), word.into()], 1, None)
                    .unwrap();
            assert!(candidates.iter().any(|c| c.get_id().is_some_and(|id| id == expected)));
        }
    }

    #[test]
    fn command_for_completion_preserves_canonical_subcommands() {
        let root = cli::raw_command_for_completion();
        for (parent, alias, name) in [
            (None, "i", "install"),
            (None, "up", "update"),
            (None, "rm", "remove"),
            (None, "un", "remove"),
            (None, "uninstall", "remove"),
            (Some("pm"), "ls", "list"),
        ] {
            let mut words = vec!["vp"];
            words.extend(parent);
            words.push("");
            let names = values(&words);
            assert!(names.iter().any(|n| n == name));
            assert!(!names.iter().any(|n| n == alias));
            let command = parent.map_or(&root, |p| root.find_subcommand(p).unwrap());
            assert_eq!(command.find_subcommand(alias).unwrap().get_name(), name);
        }
        assert!(values(&["vp", "i"]).contains(&"install".into()));
        assert!(!values(&["vp", "i"]).contains(&"i".into()));
        assert_eq!(values(&["vp", "rm"]), ["rm"]);
        assert_eq!(values(&["vp", "fo"]), ["format"]);
        assert_eq!(values(&["vp", "un"]), ["un", "uninstall", "unlink"]);
        assert_eq!(values(&["vp", "ls"]), ["ls"]);
        assert!(values(&["vp", "pm", "ls"]).is_empty());
        assert_eq!(values(&["vp", "pm", "ls", "--"]), values(&["vp", "pm", "list", "--"]));
        assert!(values(&["vp", "help", "rebu"]).contains(&"rebuild".into()));
        let local = values(&["node_modules/.bin/vp", ""]);
        assert!(local.contains(&"install".into()) && local.contains(&"run".into()));
        for name in ["env", "upgrade", "implode", "node", "list", "rebuild"] {
            assert!(!local.contains(&name.into()), "{name}");
        }
        for name in ["create", "migrate", "config", "hooks", "staged", "help"] {
            assert!(local.contains(&name.into()), "{name}");
        }
    }

    #[test]
    fn completes_after_a_chdir_value_that_names_a_subcommand() {
        for dir in ["dev", "run", "i", "web", "./dev", "missing"] {
            assert_eq!(values(&["vp", "-C", dir, "env", "us"]), ["use"]);
        }
        assert_eq!(values(&["vp", "-Cdev", "env", "us"]), ["use"]);
        let options = values(&["vp", "-Cmissing", "run", ""]);
        assert!(options.contains(&"--filter".into()));
        assert!(options.iter().all(|s| s.starts_with('-')));
    }

    #[test]
    fn prefers_tasks_until_an_option_is_started() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("package.json"), r#"{"scripts":{"dev":"serve"}}"#)
            .unwrap();
        let cwd = vt_path::AbsolutePathBuf::new(project.path().to_owned()).unwrap();
        assert_eq!(values_in(cwd.clone(), &["vpr", ""]), ["dev"]);
        assert_eq!(values_in(cwd.clone(), &["vp", "run", ""]), ["dev"]);
        assert!(values_in(cwd.clone(), &["vpr", "-"]).contains(&"--parallel".into()));
        assert!(values_in(cwd, &["vp", "run", "--"]).contains(&"--filter".into()));
    }

    #[test]
    fn prefers_test_subcommands_until_an_option_is_started() {
        let (project, dist) = vitest::tests::fixture();
        std::fs::write(dist.join("bin.js"), "").unwrap();
        let cwd = vt_path::AbsolutePathBuf::new(project.path().to_owned()).unwrap();
        let commands = values_in(cwd.clone(), &["vp", "test", ""]);
        assert!(commands.contains(&"run".into()));
        assert!(commands.iter().all(|s| !s.starts_with('-')));
        assert!(values_in(cwd, &["vp", "test", "-"]).contains(&"--coverage".into()));
    }

    #[test]
    fn wrapper_options_stop_at_the_target() {
        for cmd in ["run", "exec"] {
            assert_eq!(values(&["vp", cmd, "--fil"]), ["--filter"]);
            assert!(values(&["vp", cmd, "target", "--fil"]).is_empty());
            assert!(values(&["vp", cmd, "--filter", "dev", "target", "--"]).is_empty());
        }
        assert_eq!(values(&["vpr", "--fil"]), ["--filter"]);
        assert!(values(&["vpr", "target", "--log", ""]).is_empty());
        assert_eq!(values(&["vpr", "--log", ""]), ["interleaved", "labeled", "grouped"]);
    }
}
