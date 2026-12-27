#![warn(clippy::print_stdout, clippy::print_stderr)]

mod engine;
mod path;
mod request;
mod shells;
mod tasks;
mod vitest;

use shells::ShellDialect;
use std::{env, process::ExitCode};
use vp_shared::output::print_stdout;

#[cfg(unix)]
pub(crate) use vitest::first_test_word;
#[cfg(all(test, unix))]
pub(crate) use vitest::tests;

pub(crate) fn enabled() -> bool {
    env::var("VP_COMPLETE").is_ok_and(|s| !matches!(s.trim(), "" | "0"))
}

pub(crate) fn try_handle_completion(args: &[String]) -> Option<ExitCode> {
    if !enabled() {
        return None;
    }
    let Some(shell) = ShellDialect::parse(&env::var("VP_COMPLETE").ok()?) else {
        return Some(ExitCode::FAILURE);
    };
    if let Some(output) = shell.handle(args) {
        print_stdout(format_args!("{output}"));
    }
    Some(ExitCode::SUCCESS)
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;
    use vp_shared::EnvConfig;

    #[test]
    fn disabled_completion_ignores_the_payload() {
        for value in [None, Some(""), Some("  "), Some("0")] {
            EnvConfig::with_vars([("VP_COMPLETE", value)], |_| {
                assert_eq!(try_handle_completion(&["vp".into(), "--".into()]), None);
            });
        }
        EnvConfig::with_vars([("VP_COMPLETE", "unknown")], |_| {
            assert_eq!(try_handle_completion(&["vp".into()]), Some(ExitCode::FAILURE));
        });
    }
}
