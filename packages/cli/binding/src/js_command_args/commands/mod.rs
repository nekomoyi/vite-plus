mod common;
mod config;
mod create;
mod hooks;
mod migrate;
mod staged;

pub(crate) fn completion_commands() -> [clap::Command; 5] {
    [
        create::create_command(),
        migrate::migrate_command(),
        config::config_command(),
        hooks::hooks_command(),
        staged::staged_command(),
    ]
}
