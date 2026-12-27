//! Rebuild only the selected delegated command. Never load a project's binding.
#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{collections::BTreeSet, path::Path};

use clap::{Arg, ArgAction, Command, ValueHint, builder::PossibleValuesParser};
use vp_shared::completion_metadata::{
    CliMetadata, CommandMetadata, OptionMetadata, PathHint, ValueMode,
};

use super::metadata;

fn read_metadata(scripts_dir: &Path) -> Option<CliMetadata> {
    let (_, data) = metadata::read_metadata::<CliMetadata>(scripts_dir, "cli.json")?;
    valid_commands(&data.commands, true).then_some(data)
}

pub(super) fn command(scripts_dir: &Path, name: &str) -> Option<Command> {
    let selected = read_metadata(scripts_dir)?.commands.into_iter().find(|cmd| cmd.name == name)?;
    // Top-level names and aliases belong to the launcher. A package must not
    // introduce an alias that collides with another launcher command.
    Some(build_command(selected).alias(None::<&str>))
}

fn valid_commands(commands: &[CommandMetadata], top_level: bool) -> bool {
    let mut names = BTreeSet::new();
    commands.len() <= 64
        && commands.iter().all(|cmd| {
            cmd.aliases.len() <= 16
                && std::iter::once(&cmd.name).chain(&cmd.aliases).all(|name| {
                    name.len() <= 64
                        && name.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
                        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                        && names.insert(name)
                })
                && cmd.about.len() <= 16384
                && (cmd.subcommands.is_empty()
                    || (top_level && valid_commands(&cmd.subcommands, false)))
                && valid_arguments(cmd)
        })
}

fn valid_arguments(cmd: &CommandMetadata) -> bool {
    let mut flags = BTreeSet::new();
    let mut names = BTreeSet::new();
    cmd.options.len() <= 2048
        && cmd.options.iter().all(|opt| {
            metadata::valid_option(&opt.flags, &opt.description)
                && opt.flags.iter().all(|flag| flags.insert(flag))
                && (opt.value_mode != ValueMode::None
                    || (opt.value_hint.is_none()
                        && opt.provider.is_none()
                        && opt.possible_values.is_empty()))
                && opt.possible_values.len() <= 256
                && opt.possible_values.iter().all(|v| {
                    (1..=256).contains(&v.len())
                        && v.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                })
        })
        && cmd.positionals.len() <= 64
        && cmd.positionals.iter().enumerate().all(|(i, arg)| {
            (1..=64).contains(&arg.name.len())
                && arg.name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && names.insert(&arg.name)
                && arg.description.len() <= 16384
                && (i + 1 == cmd.positionals.len() || !(arg.multiple || arg.last || arg.trailing))
                && (!arg.trailing || (arg.multiple && !arg.last))
        })
}

fn hint(hint: Option<PathHint>) -> ValueHint {
    match hint {
        Some(PathHint::DirPath) => ValueHint::DirPath,
        Some(PathHint::FilePath) => ValueHint::FilePath,
        Some(PathHint::AnyPath) => ValueHint::AnyPath,
        None => ValueHint::Other,
    }
}

fn option(opt: OptionMetadata) -> Arg {
    let arg = metadata::option_arg(&opt.flags, &opt.description);
    if opt.value_mode == ValueMode::None {
        return arg.action(if opt.repeatable { ArgAction::Count } else { ArgAction::SetTrue });
    }
    let mut arg = arg
        .action(if opt.repeatable { ArgAction::Append } else { ArgAction::Set })
        .num_args(if opt.value_mode == ValueMode::Optional { 0..=1 } else { 1..=1 })
        .value_hint(hint(opt.value_hint));
    if let Some(provider) = opt.provider {
        arg = arg.add(provider);
    }
    if !opt.possible_values.is_empty() {
        arg = arg.value_parser(PossibleValuesParser::new(opt.possible_values));
    }
    arg
}

fn build_command(cmd: CommandMetadata) -> Command {
    Command::new(cmd.name)
        .about(cmd.about)
        .visible_aliases(cmd.aliases)
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .args(cmd.options.into_iter().map(option))
        .args(cmd.positionals.into_iter().enumerate().map(|(i, arg)| {
            let mut positional = Arg::new(arg.name)
                .index(i + 1)
                .help(arg.description)
                .value_hint(hint(arg.value_hint))
                .last(arg.last)
                .trailing_var_arg(arg.trailing);
            if let Some(provider) = arg.provider {
                positional = positional.add(provider);
            }
            if arg.multiple { positional.num_args(0..) } else { positional }
        }))
        .subcommands(cmd.subcommands.into_iter().map(build_command))
}

#[cfg(test)]
mod tests;
