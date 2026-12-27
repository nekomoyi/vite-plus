#![warn(clippy::print_stdout, clippy::print_stderr)]

use clap_complete::env::{Elvish, EnvCompleter, Fish, Powershell, Zsh};
use std::env;

use super::{
    engine::{self, Candidate},
    path,
    request::Request,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShellDialect {
    Bash,
    Zsh,
    Fish,
    PowerShell,
    Elvish,
}

impl ShellDialect {
    pub fn parse(shell: &str) -> Option<Self> {
        let name = shell.trim().rsplit(['/', '\\']).next()?.to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            "pwsh" | "powershell" | "powershell_ise" => Some(Self::PowerShell),
            "elvish" => Some(Self::Elvish),
            _ => None,
        }
    }

    fn registration(self, exe: &str) -> Option<String> {
        let shell: &dyn EnvCompleter = match self {
            Self::Bash => return Some(include_str!("../../../completion-register.bash").into()),
            Self::Zsh => &Zsh,
            Self::Fish => &Fish,
            Self::PowerShell => &Powershell,
            Self::Elvish => &Elvish,
        };
        let mut buf = Vec::new();
        shell.write_registration("VP_COMPLETE", "vp", "vp", exe, &mut buf).ok()?;
        String::from_utf8(buf).ok()
    }

    pub fn handle(self, args: &[String]) -> Option<String> {
        if args.len() == 1 {
            let exe = std::path::Path::new(&args[0]);
            if exe.is_relative() && exe.components().count() > 1 {
                return self.registration(env::current_dir().ok()?.join(exe).to_str()?);
            }
            return self.registration(&args[0]);
        }
        if args.get(1)? != "--" {
            return None;
        }
        let cwd = vt_path::current_dir().ok()?;
        let words = args[2..].to_vec();
        let index = match self {
            Self::Fish | Self::PowerShell => words.len().checked_sub(1)?,
            _ => env::var("_CLAP_COMPLETE_INDEX").ok()?.parse().ok()?,
        };
        let request = Request::new(words, index, cwd)?;
        let mut response = engine::complete(&request);
        path::enumerate(&mut response, request.current(), false);
        Some(legacy(
            self,
            &response.candidates,
            &env::var("_CLAP_IFS").unwrap_or_else(|_| "\n".into()),
        ))
    }
}

fn legacy(shell: ShellDialect, items: &[Candidate], ifs: &str) -> String {
    if matches!(shell, ShellDialect::Fish | ShellDialect::PowerShell) {
        let mut output = String::new();
        for item in items {
            output.push_str(&item.value);
            if let Some(help) = &item.description {
                output.push('\t');
                output.push_str(help.lines().next().unwrap_or_default());
            }
            output.push('\n');
        }
        return output;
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
    fn legacy_requests_do_not_change_the_process_directory() {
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
    }

    #[test]
    fn shell_names_and_legacy_transport() {
        use ShellDialect::*;
        for (name, shell) in [
            ("/bin/bash", Bash),
            ("PwSh.exe", PowerShell),
            (r"C:\bin\powershell_ise.exe", PowerShell),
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
        assert!(Bash.handle(&["vp".into(), "exec".into(), "--".into()]).is_none());
    }
}
