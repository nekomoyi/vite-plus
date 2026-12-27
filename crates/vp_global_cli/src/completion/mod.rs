#![warn(clippy::print_stdout, clippy::print_stderr)]

mod cli_metadata;
mod engine;
mod metadata;
mod path;
mod providers;
mod request;
mod shells;
mod tasks;
mod vitest;

use shells::ShellDialect;
use std::{env, fs, path::PathBuf, process::ExitCode};
use vp_shared::{EnvConfig, output::print_stdout};

pub(crate) use shells::nu::render_installed_hook as render_installed_nu_hook;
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

// Keep the public link across upgrades. Only trust a link that currently
// points at this executable, never a command found by searching PATH.
fn resolve_pinned_exe() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    let target = fs::canonicalize(&exe).ok()?;
    let dirs = &EnvConfig::get().dirs;
    let public = dirs.bin.join(vp_shared::VP_BINARY_NAME);
    let managed = crate::commands::global::install::package_shim_target();
    #[cfg(unix)]
    {
        let brew = crate::homebrew::current().and_then(|h| h.public_binary());
        for path in [Some(public), brew, Some(managed)].into_iter().flatten() {
            if fs::canonicalize(&path).is_ok_and(|p| p == target)
                && !request::is_local_bin(path.as_path())
            {
                return Some(path.as_path().to_owned());
            }
        }
    }
    #[cfg(windows)]
    if dirs.owns_windows_trampoline(public.as_path())
        && fs::canonicalize(&managed).is_ok_and(|p| p == target)
    {
        return Some(public.as_path().to_owned());
    }
    (exe.is_absolute() && !request::is_local_bin(&exe)).then_some(exe)
}

#[cfg(test)]
mod dispatch_tests {
    use super::*;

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

    #[cfg(unix)]
    #[test]
    fn registration_keeps_the_public_symlink_across_upgrades() {
        use std::os::unix::fs::symlink;
        let home = tempfile::tempdir().unwrap();
        EnvConfig::with_vars(
            [
                (vp_shared::env_vars::VP_HOME, home.path().as_os_str()),
                ("_CLAP_COMPLETE_INDEX", "3".as_ref()),
                ("VP_COMPLETE", "bash".as_ref()),
                (vp_shared::env_vars::VP_SELF_SETUP_NO_MODIFY_PATH, "1".as_ref()),
            ],
            |config| {
                fs::create_dir_all(&config.dirs.bin).unwrap();
                let path = config.dirs.bin.join("vp");
                symlink(env::current_exe().unwrap(), &path).unwrap();
                let pinned = resolve_pinned_exe().unwrap();
                assert_eq!(pinned, path.as_path());
                assert!(enabled());
                let script = ShellDialect::Bash.handle(&["vp".into()]).unwrap();
                assert!(script.contains(pinned.to_str().unwrap()));
                fs::remove_file(&path).unwrap();
                symlink("next", &path).unwrap();
                assert_eq!(fs::read_link(pinned).unwrap(), std::path::Path::new("next"));
                assert_ne!(resolve_pinned_exe().unwrap(), path.as_path());
            },
        );
    }
}
