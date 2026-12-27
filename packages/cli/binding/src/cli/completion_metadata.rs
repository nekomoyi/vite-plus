//! Export the local CLI's Clap declarations for the package build.
#![warn(clippy::print_stdout, clippy::print_stderr)]

use clap::{Arg, ArgAction, Command, CommandFactory, Subcommand, ValueHint};
use vp_cli_help::completion_args::{annotate_run_command, exec_completion_command};
use vp_shared::completion_metadata::{
    CliMetadata, CommandMetadata, CommandOwnership, CompletionProvider, OptionMetadata, PathHint,
    PositionalMetadata, ValueMode,
};

use super::CLIArgs;

fn hint(arg: &Arg) -> Option<PathHint> {
    match arg.get_value_hint() {
        ValueHint::DirPath => Some(PathHint::DirPath),
        ValueHint::FilePath => Some(PathHint::FilePath),
        ValueHint::AnyPath => Some(PathHint::AnyPath),
        _ => None,
    }
}

pub(crate) fn describe(command: &Command) -> CommandMetadata {
    let mut options = Vec::new();
    let mut positionals = Vec::new();
    for arg in command.get_arguments().filter(|arg| !arg.is_hide_set()) {
        let description = arg
            .get_help()
            .or_else(|| arg.get_long_help())
            .and_then(|help| help.to_string().lines().next().map(str::to_owned))
            .unwrap_or_default();
        let value_hint = hint(arg);
        let provider = arg.get::<CompletionProvider>().copied();
        let range = arg.get_num_args().unwrap();
        if arg.is_positional() {
            positionals.push(PositionalMetadata {
                name: arg.get_id().to_string(),
                value_hint,
                provider,
                multiple: range.max_values() > 1 || matches!(arg.get_action(), ArgAction::Append),
                last: arg.is_last_set(),
                trailing: arg.is_trailing_var_arg_set(),
                description,
            });
            continue;
        }
        let shorts = arg
            .get_short_and_visible_aliases()
            .unwrap_or_default()
            .into_iter()
            .map(|c| format!("-{c}"));
        let longs = arg
            .get_long_and_visible_aliases()
            .unwrap_or_default()
            .into_iter()
            .map(|s| format!("--{s}"));
        let value_mode = match (range.min_values(), range.max_values()) {
            (0, 0) => ValueMode::None,
            (0, 1) => ValueMode::Optional,
            (1, 1) => ValueMode::Required,
            _ => panic!("Unsupported option arity for {arg}"),
        };
        options.push(OptionMetadata {
            flags: shorts.chain(longs).collect(),
            value_mode,
            repeatable: matches!(arg.get_action(), ArgAction::Append | ArgAction::Count),
            value_hint,
            provider,
            possible_values: arg
                .get_possible_values()
                .into_iter()
                .filter(|v| !v.is_hide_set())
                .map(|v| v.get_name().to_owned())
                .collect(),
            description,
        });
    }
    let name = command.get_name();
    CommandMetadata {
        name: name.strip_prefix("vp ").unwrap_or(name).to_owned(),
        aliases: command.get_visible_aliases().map(str::to_owned).collect(),
        about: command.get_about().map(ToString::to_string).unwrap_or_default(),
        subcommands: command
            .get_subcommands()
            .filter(|cmd| !cmd.is_hide_set() && cmd.get_name() != "help")
            .map(describe)
            .collect(),
        options,
        positionals,
    }
}

pub(crate) fn export_cli_completion_metadata_json() -> String {
    let cli = CLIArgs::command();
    let native = cli
        .get_subcommands()
        .filter(|cmd| {
            !cmd.is_hide_set()
                && !vp_pm_cli::PackageManagerCommand::has_subcommand(cmd.get_name())
                && cmd.get::<CommandOwnership>() != Some(&CommandOwnership::ExternalTool)
                && cmd.get_name() != "toolchain"
        })
        .map(|cmd| match cmd.get_name() {
            "run" => annotate_run_command(cmd.clone()),
            "exec" => exec_completion_command(),
            _ => cmd.clone(),
        });
    let commands = crate::js_command_args::completion_commands()
        .into_iter()
        .chain(native)
        .map(|mut cmd| {
            cmd.build();
            describe(&cmd)
        })
        .collect();
    serde_json::to_string(&CliMetadata { commands }).expect("serialize CLI completion metadata")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vp_cli_help::completion_args::run_fallback_command;

    use super::*;

    #[test]
    fn exports_delegated_commands_and_providers() {
        let metadata: CliMetadata =
            serde_json::from_str(&export_cli_completion_metadata_json()).unwrap();
        let commands: BTreeMap<_, _> =
            metadata.commands.iter().map(|cmd| (cmd.name.as_str(), cmd)).collect();
        assert_eq!(commands.len(), metadata.commands.len());
        assert_eq!(
            commands.keys().copied().collect::<Vec<_>>(),
            ["cache", "check", "config", "create", "exec", "hooks", "migrate", "run", "staged"]
        );
        for (name, provider) in
            [("run", CompletionProvider::Tasks), ("exec", CompletionProvider::Bins)]
        {
            let cmd = commands[name];
            assert_eq!(cmd.positionals[0].provider, Some(provider));
            assert!(cmd.positionals[1].trailing);
            assert!(cmd.positionals[1].provider.is_none());
            for flag in
                if name == "run" { &["--filter"][..] } else { &["--filter", "--resume-from"] }
            {
                let option =
                    cmd.options.iter().find(|opt| opt.flags.iter().any(|f| f == flag)).unwrap();
                assert_eq!(option.provider, Some(CompletionProvider::Packages));
            }
        }
    }

    #[test]
    fn run_fallback_matches_vite_task_run_command() {
        let flags = |mut cmd: Command| {
            cmd.build();
            let mut result = BTreeMap::new();
            for opt in describe(&cmd).options {
                for flag in opt.flags {
                    result.insert(flag, (opt.value_mode, opt.possible_values.clone()));
                }
            }
            result
        };
        let vt = vt::Command::command();
        assert_eq!(
            flags(run_fallback_command()),
            flags(vt.find_subcommand("run").unwrap().clone())
        );
    }
}
