#![warn(clippy::print_stdout, clippy::print_stderr)]

mod bash;
mod bash_lexer;
mod fish;
pub(super) mod nu;
mod powershell;
mod zsh;

use clap_complete::env::{Elvish, EnvCompleter};
use std::env;

use super::{
    engine::{self, Candidate},
    path,
    request::Request,
    resolve_pinned_exe,
};
use crate::commands::env::setup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShellDialect {
    Bash,
    Zsh,
    Fish,
    Nu,
    PowerShell,
    Elvish,
}

#[derive(PartialEq, Eq)]
enum Transport {
    Registration,
    Native,
    Legacy,
}

impl ShellDialect {
    pub fn parse(shell: &str) -> Option<Self> {
        let name = shell.trim().rsplit(['/', '\\']).next()?.to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            "nu" | "nushell" => Some(Self::Nu),
            "pwsh" | "powershell" | "powershell_ise" => Some(Self::PowerShell),
            "elvish" => Some(Self::Elvish),
            _ => None,
        }
    }

    fn transport(self, args: &[String]) -> Option<Transport> {
        if args.len() == 1 {
            return Some(Transport::Registration);
        }
        if args.get(1)? != "--" {
            return None;
        }
        let native = match self {
            Self::Bash => env::var_os("_VP_COMP_LINE").is_some(),
            Self::Elvish => false,
            _ => {
                env::var_os("_VP_COMPLETE_INDEX").is_some()
                    || (self == Self::Nu && env::var_os("COMP_LINE").is_some())
            }
        };
        Some(if native { Transport::Native } else { Transport::Legacy })
    }

    fn registration(self, exe: &str) -> Option<String> {
        Some(match self {
            Self::Bash => include_str!("hooks/bash.sh")
                .replace("__VP_EXE__", &setup::escape_posix_double_quoted_string(exe)),
            Self::Zsh => include_str!("hooks/zsh.zsh")
                .replace("__VP_EXE__", &setup::escape_posix_double_quoted_string(exe)),
            Self::Fish => include_str!("hooks/fish.fish")
                .replace("__VP_EXE__", &setup::escape_fish_double_quoted_string(exe)),
            Self::Nu => nu::registration(&setup::escape_nu_double_quoted_string(exe)),
            Self::PowerShell => include_str!("hooks/pwsh.ps1")
                .replace("__VP_EXE__", &setup::escape_powershell_single_quoted_string(exe)),
            Self::Elvish => {
                let mut buf = Vec::new();
                Elvish.write_registration("VP_COMPLETE", "vp", "vp", exe, &mut buf).ok()?;
                String::from_utf8(buf).ok()?
            }
        })
    }

    // Fish -xpc has already expanded previous tokens. Other shells send
    // source words. Preserve a quoted tilde for the current path request.
    fn decode_words(self, words: &mut [String], index: usize) -> bool {
        let expanded = self == Self::Fish && env::var("_VP_FISH_RAW").as_deref() != Ok("1");
        let mut literal = false;
        for (i, word) in words.iter_mut().enumerate().take(index + 1) {
            let value = match self {
                Self::Fish if expanded && i != index => continue,
                Self::Fish => fish::unquote(word, true),
                Self::Zsh => fish::unquote(word, false),
                Self::Nu => nu::unquote(word),
                Self::PowerShell => powershell::unquote(word),
                _ => unreachable!(),
            };
            if i == index {
                literal = value.starts_with('~') && !word.starts_with('~');
            }
            *word = if i != index && word.starts_with('~') {
                path::expand_home(&value).to_string_lossy().into_owned()
            } else {
                value
            };
        }
        literal
    }

    pub fn handle(self, args: &[String]) -> Option<String> {
        let transport = self.transport(args)?;
        if transport == Transport::Registration {
            return self.registration(resolve_pinned_exe()?.to_str()?);
        }
        let cwd = vt_path::current_dir().ok()?;
        let mut words = args[2..].to_vec();
        if transport == Transport::Legacy {
            let index = match self {
                Self::Fish | Self::PowerShell => words.len().checked_sub(1)?,
                _ => env::var("_CLAP_COMPLETE_INDEX").ok()?.parse().ok()?,
            };
            let request = Request::new(words, index, cwd)?;
            let mut response = engine::complete(&request);
            path::enumerate(&mut response, request.current(), false);
            return Some(legacy(
                self,
                &response.candidates,
                &env::var("_CLAP_IFS").unwrap_or_else(|_| "\n".into()),
            ));
        }
        if self == Self::Bash {
            return bash::complete(cwd);
        }
        let index = if self == Self::Nu && env::var_os("_VP_COMPLETE_INDEX").is_none() {
            let line = env::var("COMP_LINE").ok()?;
            let point = env::var("COMP_POINT").ok()?.parse().ok()?;
            words = nu::tokenize(line.get(..point).unwrap_or(&line));
            words.len().checked_sub(1)?
        } else {
            env::var("_VP_COMPLETE_INDEX").ok()?.parse().ok()?
        };
        if index == 0 || index > words.len() {
            return None;
        }
        if self == Self::PowerShell
            && let Some(current) = words.get_mut(index)
            && let Ok(raw) = env::var("_VP_PWSH_RAW_CUR")
        {
            *current = raw;
        }
        let literal_tilde = self.decode_words(&mut words, index);
        let request = Request::new(words, index, cwd)?;
        let mut response = engine::complete(&request);
        // Zsh's native _files would expand ~ after stripping an attached flag.
        let literal_tilde = literal_tilde
            || response.path_request.as_ref().is_some_and(|path| {
                !path.flag_prefix.is_empty()
                    && request
                        .current()
                        .strip_prefix(&path.flag_prefix)
                        .is_some_and(|v| v.starts_with('~'))
            });
        if self == Self::Zsh
            && !literal_tilde
            && let Some(files) = zsh::files(&response)
        {
            return Some(files);
        }
        path::enumerate(&mut response, request.current(), literal_tilde);
        Some(match self {
            Self::Zsh => zsh::render(&response, literal_tilde),
            Self::Fish => fish::render(&response.candidates),
            Self::Nu => nu::render(&response.candidates, literal_tilde),
            Self::PowerShell => powershell::render(&response.candidates, literal_tilde),
            _ => unreachable!(),
        })
    }
}

fn legacy(shell: ShellDialect, items: &[Candidate], ifs: &str) -> String {
    if matches!(shell, ShellDialect::Fish | ShellDialect::PowerShell) {
        return fish::render(items);
    }
    items
        .iter()
        .map(|item| {
            if shell != ShellDialect::Zsh {
                return item.value.clone();
            }
            let mut value = item.value.replace('\\', "\\\\").replace(':', "\\:");
            if let Some(help) = &item.description {
                value.push(':');
                value.push_str(&help.replace('\\', "\\\\"));
            }
            value
        })
        .collect::<Vec<_>>()
        .join(ifs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::CandidateKind;

    #[test]
    fn legacy_and_native_requests_do_not_change_the_process_directory() {
        use vp_shared::EnvConfig;
        let cwd = vt_path::current_dir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().to_str().unwrap();
        let args =
            ["vp", "--", "vp", "-C", target, "env", "list-remote", "--sort", ""].map(str::to_owned);
        EnvConfig::with_vars([("_CLAP_COMPLETE_INDEX", "6"), ("_CLAP_IFS", "|")], |_| {
            assert_eq!(ShellDialect::Bash.handle(&args).unwrap(), "asc|desc");
            assert_eq!(vt_path::current_dir().unwrap(), cwd);
        });
        EnvConfig::with_vars([("_VP_COMPLETE_INDEX", "3"), ("_VP_PWSH_RAW_CUR", "scr")], |_| {
            let args = ["vp", "--", "vp", "-Cmissing", "run", "scr"].map(str::to_owned);
            assert_eq!(ShellDialect::PowerShell.handle(&args).unwrap(), "");
            assert_eq!(vt_path::current_dir().unwrap(), cwd);
        });
    }

    #[test]
    fn attached_tilde_is_literal_and_only_separate_unquoted_tilde_expands() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(root.path().join("~/code")).unwrap();
        std::fs::create_dir_all(home.join("config")).unwrap();
        vp_shared::EnvConfig::with_vars([("HOME", &home), ("USERPROFILE", &home)], |_| {
            for (line, expected) in [
                ("vpr -C=~/co", "-C=~/code"),
                ("vpr -C~/co", "-C~/code"),
                ("vpr -C='~/co'", "-C=~/code"),
                ("vpr -C ~/co", "~/config"),
            ] {
                let line = bash_lexer::parse(line, "=:").unwrap();
                let cwd = vt_path::AbsolutePathBuf::new(root.path().to_owned()).unwrap();
                let index = line.words.len() - 1;
                let request = Request::new(line.words, index, cwd).unwrap();
                let mut response = engine::complete(&request);
                path::enumerate(&mut response, request.current(), line.literal_tilde);
                assert_eq!(response.candidates.len(), 1);
                assert_eq!(
                    response.candidates[0].value,
                    format!("{expected}{}", std::path::MAIN_SEPARATOR)
                );
            }
        });
    }

    #[test]
    fn fish_decodes_previous_words_only_for_the_raw_fallback() {
        for (raw, expected) in [("1", "team web"), ("0", "'team web'")] {
            vp_shared::EnvConfig::with_vars([("_VP_FISH_RAW", raw)], |_| {
                let mut words = ["vpr", "-C", "'team web'", "'check:t"].map(str::to_owned);
                ShellDialect::Fish.decode_words(&mut words, 3);
                assert_eq!(words, ["vpr", "-C", expected, "check:t"]);
            });
        }
    }

    #[test]
    fn shell_names_and_legacy_transport() {
        use ShellDialect::*;
        for (name, shell) in [
            ("/bin/bash", Bash),
            ("PwSh.exe", PowerShell),
            (r"C:\bin\powershell_ise.exe", PowerShell),
            ("nushell", Nu),
        ] {
            assert_eq!(ShellDialect::parse(name), Some(shell));
        }
        let items = [
            Candidate {
                value: r"a:b\c".into(),
                description: Some(r"help:\test".into()),
                kind: CandidateKind::Value,
            },
            Candidate { value: "second".into(), description: None, kind: CandidateKind::Value },
        ];
        assert_eq!(legacy(Bash, &items, "|"), r"a:b\c|second");
        assert_eq!(legacy(Zsh, &items, "|"), r"a\:b\\c:help:\\test|second");
        for shell in [Fish, PowerShell] {
            assert_eq!(legacy(shell, &items, "|"), "a:b\\c\thelp:\\test\nsecond\n");
        }
        for shell in [Bash, Zsh, Fish, PowerShell] {
            assert!(legacy(shell, &[], "|").is_empty());
        }
        assert!(Bash.transport(&["vp".into(), "exec".into(), "--".into()]).is_none());
    }
}
