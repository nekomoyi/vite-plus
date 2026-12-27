#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{ffi::OsStr, path::PathBuf};

use clap::{Arg, Command, Subcommand, ValueHint};
use clap_complete::{ArgValueCompleter, CompletionCandidate};
use vp_cli_help::completion_args::{
    annotate_package_query, exec_completion_command, run_fallback_command,
};
use vp_shared::completion_metadata::{CommandOwnership, CompletionProvider};

use super::{
    cli_metadata, providers,
    request::{EntryKind, Request},
    tasks, vitest,
};
use crate::{
    cli,
    js_executor::{JsExecutor, migrate_uses_global_cli},
};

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
    FilesWithExtensions(&'static [&'static str]),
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
    pub(super) fn paths(&mut self, mode: PathMode, flag_prefix: &str) {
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

fn apply_arg_providers(cmd: Command) -> Command {
    cmd.mut_args(|arg| {
        let id = match arg.get::<CompletionProvider>() {
            Some(CompletionProvider::Packages) => "vp::packages",
            Some(CompletionProvider::Dependencies) => "vp::dependencies",
            Some(CompletionProvider::Tasks) => "vp::tasks",
            Some(CompletionProvider::Bins) => "vp::bins",
            Some(CompletionProvider::EnvScopes) => "vp::scopes",
            Some(CompletionProvider::EnvVersions) => "vp::versions",
            None => match arg.get_value_hint() {
                ValueHint::DirPath => "vp::dirs",
                ValueHint::FilePath | ValueHint::AnyPath => "vp::paths",
                _ => return arg,
            },
        };
        arg.add(provider(id))
    })
    .mut_subcommands(apply_arg_providers)
}

// Only package-manager filters select packages. Vite uses --filter for debug logs.
fn annotate_pm_filters(cmd: Command) -> Command {
    annotate_package_query(cmd).mut_subcommands(annotate_pm_filters)
}

// clap_complete keeps interpreting flags after a trailing positional, even
// when they belong to the child process. Parse only the completed words.
fn forwarding(cmd: &Command, words: &[String]) -> bool {
    let (cmd, words, target) = match cmd.get_name() {
        "run" | "exec" => {
            let Some(target) = cmd.get_positionals().find(|arg| arg.get_index() == Some(1)) else {
                return false;
            };
            (cmd, words, target.get_id().as_str())
        }
        "env" if words.len() > 1 => {
            let Some(child) = cmd.find_subcommand(&words[1]) else { return false };
            if child.get_name() != "exec" {
                return false;
            }
            (child, &words[1..], "command")
        }
        _ => return false,
    };
    cmd.clone()
        .ignore_errors(true)
        .try_get_matches_from(words)
        .is_ok_and(|matches| matches.contains_id(target))
}

fn delegated_command(request: &Request, name: &str) -> Option<Command> {
    let cwd = request.cwd.get()?;
    let executor = JsExecutor::new(None);
    let scripts = if !request.local_bin && name == "migrate" && migrate_uses_global_cli(cwd) {
        executor.get_scripts_dir()
    } else {
        executor.resolve_project_scripts_dir(cwd)
    }
    .ok()?;
    cli_metadata::command(scripts.as_path(), name)
}

fn command(request: &Request) -> Command {
    let mut root = cli::raw_command_for_completion().subcommand(
        Command::new("doc").hide(true).disable_help_flag(true).add(CommandOwnership::ExternalTool),
    );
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
    let name = request.words[1].as_str();
    if request.words.len() > 2
        && let Some(selected) = root.find_subcommand(name)
    {
        if name == "test" {
            if let Some(cwd) = request.cwd.get()
                && let Ok(scripts) = JsExecutor::new(None).resolve_project_scripts_dir(cwd)
            {
                root = vitest::with_test_completion(
                    root,
                    &request.words,
                    cwd.as_path(),
                    scripts.as_path(),
                );
            }
        } else if selected.get::<CommandOwnership>() == Some(&CommandOwnership::Delegated) {
            root = root.mut_subcommand(name, |fallback| {
                delegated_command(request, name).unwrap_or_else(|| match name {
                    "run" => run_fallback_command(),
                    "exec" => exec_completion_command(),
                    _ => fallback,
                })
            });
        }
    }
    let root = root.mut_subcommands(|cmd| {
        if cmd.get_name() == "list"
            || vp_pm_cli::PackageManagerCommand::has_subcommand(cmd.get_name())
        {
            annotate_pm_filters(cmd)
        } else {
            cmd
        }
    });
    apply_arg_providers(root)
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
    if request.entry == EntryKind::Vpx {
        providers::vpx(request, &mut response);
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
            Some("vp::packages") => {
                if let Some(cwd) = request.cwd.get()
                    && let Some(partial) = prefix.strip_prefix(value.as_ref())
                {
                    response.candidates.extend(providers::packages(cwd, partial, &value));
                }
            }
            Some("vp::dependencies") => {
                if !prefix.starts_with('-')
                    && let Some(cwd) = request.cwd.get()
                {
                    response.candidates.extend(providers::dependencies(cwd, prefix));
                }
            }
            Some("vp::bins") => {
                if providers::explicit_path(prefix) {
                    response.paths(PathMode::Any, "");
                } else if !prefix.starts_with('-')
                    && let Some(cwd) = request.cwd.get()
                {
                    response.candidates.extend(providers::binaries(cwd, prefix));
                }
            }
            Some("vp::versions") => {
                if !prefix.starts_with('-') && request.cwd.get().is_some() {
                    response.candidates.extend(providers::versions(
                        parent,
                        &words[2..words.len() - 1],
                        prefix,
                    ));
                    response.keep_order = true;
                }
            }
            Some("vp::scopes") => {
                response.candidates.extend(providers::scopes(prefix));
            }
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
                        // Keep `pm ls` parseable, but only advertise `ls` at the top level.
                        if parent.get_name() == "pm" && name == "ls" {
                            continue;
                        }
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
            let mut cmd = apply_arg_providers(
                Command::new("vp").arg(Arg::new("file").long("file").value_hint(hint)),
            );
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
