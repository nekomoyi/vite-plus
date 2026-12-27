#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;
use vt_path::{AbsolutePath, AbsolutePathBuf};

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EntryKind {
    Vp,
    Vpr,
}

impl EntryKind {
    fn parse(name: &str) -> Self {
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
        let stem = name
            .rsplit_once('.')
            .filter(|(_, ext)| matches!(*ext, "exe" | "cmd" | "bat" | "ps1"))
            .map_or(name.as_str(), |(stem, _)| stem);
        match stem {
            "vpr" => Self::Vpr,
            _ => Self::Vp,
        }
    }
}

pub(super) fn is_local_bin(path: &Path) -> bool {
    let path = path.to_string_lossy().replace('\\', "/");
    path.split('/')
        .collect::<Vec<_>>()
        .windows(2)
        .any(|w| w[0].eq_ignore_ascii_case("node_modules") && w[1].eq_ignore_ascii_case(".bin"))
}

pub(super) enum EffectiveCwd {
    Valid(AbsolutePathBuf),
    Invalid,
}

impl EffectiveCwd {
    pub fn get(&self) -> Option<&AbsolutePath> {
        match self {
            Self::Valid(cwd) => Some(cwd),
            Self::Invalid => None,
        }
    }
}

pub(super) struct Request {
    pub entry: EntryKind,
    pub local_bin: bool,
    pub cwd: EffectiveCwd,
    pub words: Vec<String>,
    pub chdir_prefix: Option<&'static str>,
}

impl Request {
    pub fn new(mut words: Vec<String>, index: usize, cwd: AbsolutePathBuf) -> Option<Self> {
        if index == 0 || index > words.len() {
            return None;
        }
        if index == words.len() {
            words.push(String::new());
        }
        words.truncate(index + 1);
        let entry = EntryKind::parse(&words[0]);
        let local_bin = is_local_bin(Path::new(&words[0]));
        let mut request =
            Self { entry, local_bin, cwd: EffectiveCwd::Valid(cwd), words, chdir_prefix: None };

        let words = &mut request.words;
        words[0] = "vp".into();
        request.chdir_prefix = match (index, words[1].as_str()) {
            (1, word) if word.starts_with("-C=") => Some("-C="),
            (1, word) if word.starts_with("-C") => Some("-C"),
            (2, "-C") => Some(""),
            _ => None,
        };
        if request.chdir_prefix.is_some() {
            return Some(request);
        }
        if let Some((dir, consumed)) = crate::parse_leading_chdir(&words[1..]) {
            request.cwd = request
                .cwd
                .get()?
                .join(dir)
                .clean()
                .filter(|p| p.as_path().is_dir())
                .map_or(EffectiveCwd::Invalid, EffectiveCwd::Valid);
            words.drain(1..=consumed);
        } else if words[1] == "-C=" {
            request.cwd = EffectiveCwd::Invalid;
            words.remove(1);
        }
        if request.entry == EntryKind::Vpr {
            words.insert(1, "run".into());
        }
        Some(request)
    }

    pub fn current(&self) -> &str {
        self.words.last().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_transport_and_cursor_without_reindexing() {
        let parse = |index| {
            Request::new(
                ["vp", "test", "--cov", "later"].map(str::to_owned).into(),
                index,
                vt_path::current_dir().unwrap(),
            )
        };
        assert_eq!(parse(2).unwrap().words, ["vp", "test", "--cov"]);
        assert_eq!(parse(4).unwrap().current(), "");
        assert!(parse(0).is_none());
        assert!(parse(20).is_none());
    }

    #[test]
    fn only_a_finished_leading_chdir_is_consumed() {
        let root = tempfile::tempdir().unwrap();
        let cwd = AbsolutePathBuf::new(root.path().to_owned()).unwrap();
        for name in ["dev", "run", "i", "team web"] {
            std::fs::create_dir(cwd.join(name)).unwrap();
            for entry in ["vp", "VPR.CmD", "vpr.exe", "vpr.BAT", "vpr.PS1"] {
                for mut args in [
                    vec!["-C".to_owned(), name.to_owned()],
                    vec![format!("-C{name}")],
                    vec![format!("-C={name}")],
                ] {
                    args.insert(0, entry.into());
                    let cursor = args.len() - 1;
                    let on_value = Request::new(args.clone(), cursor, cwd.clone()).unwrap();
                    assert!(on_value.chdir_prefix.is_some());
                    assert_eq!(on_value.cwd.get().unwrap().as_path(), root.path());
                    if entry == "vp" {
                        args.push("run".into());
                    }
                    args.extend(["task", "-C", "elsewhere"].map(str::to_owned));
                    let request = Request::new(args.clone(), args.len() - 1, cwd.clone()).unwrap();
                    assert_eq!(request.words, ["vp", "run", "task", "-C", "elsewhere"]);
                    assert_eq!(request.cwd.get().unwrap().as_path(), root.path().join(name));
                }
            }
        }
    }
}
