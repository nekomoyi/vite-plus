#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{
    fs,
    path::{self, MAIN_SEPARATOR, Path, PathBuf},
};

use super::engine::{Candidate, CandidateKind, PathMode, Response};

pub(super) fn expand_home(value: &str) -> PathBuf {
    if let Ok(relative) = Path::new(value).strip_prefix("~") {
        return vp_shared::EnvConfig::get().user_home.join(relative).as_path().to_owned();
    }
    value.into()
}

pub(super) fn enumerate(response: &mut Response, current: &str, literal_tilde: bool) {
    let (Some(request), Some(cwd)) = (&response.path_request, &response.effective_cwd) else {
        return;
    };
    let Some(value) = current.strip_prefix(&request.flag_prefix) else { return };
    let literal_tilde = literal_tilde || !request.flag_prefix.is_empty();
    if value == "~" && !literal_tilde {
        response.candidates.push(Candidate {
            value: format!("{}~{MAIN_SEPARATOR}", request.flag_prefix),
            description: None,
            kind: CandidateKind::Directory,
        });
        response.no_space = true;
        return;
    }
    let (parent, prefix) =
        value.rfind(path::is_separator).map_or(("", value), |i| value.split_at(i + 1));
    let base = if literal_tilde { cwd.join(parent) } else { cwd.join(expand_home(parent)) };
    let Ok(entries) = fs::read_dir(base) else { return };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        if !name.starts_with(prefix)
            || (name.starts_with('.') && !prefix.starts_with('.'))
            || name.chars().any(char::is_control)
        {
            continue;
        }
        let mut value = format!("{}{parent}{name}", request.flag_prefix);
        let kind = if entry.path().is_dir() {
            value.push(MAIN_SEPARATOR);
            CandidateKind::Directory
        } else {
            match &request.mode {
                PathMode::DirsOnly => continue,
                PathMode::FilesWithExtensions(exts)
                    if !exts.iter().any(|ext| name.ends_with(ext)) =>
                {
                    continue;
                }
                _ => CandidateKind::File,
            }
        };
        paths.push(Candidate { value, description: None, kind });
    }
    paths.sort_by(|a, b| a.value.cmp(&b.value));
    response.no_space = paths.iter().any(|c| c.kind == CandidateKind::Directory);
    if !response.candidates.is_empty() {
        let existing: std::collections::BTreeSet<_> =
            response.candidates.iter().map(|c| &c.value).collect();
        paths.retain(|c| !existing.contains(&c.value));
    }
    response.candidates.extend(paths);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::completion::{
        engine::{self, PathRequest},
        request::Request,
    };
    use vt_path::AbsolutePathBuf;

    #[test]
    fn paths_are_opt_in_and_scoped_to_the_effective_directory() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = AbsolutePathBuf::new(temp.path().to_owned()).unwrap();
        fs::create_dir_all(cwd.join("team web/nested")).unwrap();
        fs::write(cwd.join("team web/file.ts"), "").unwrap();
        fs::write(cwd.join("team web/file.js"), "").unwrap();
        let values = |words: &[&str]| {
            let req = Request::new(
                words.iter().map(|w| (*w).into()).collect(),
                words.len() - 1,
                cwd.clone(),
            )
            .unwrap();
            let mut response = engine::complete(&req);
            enumerate(&mut response, req.current(), false);
            response.candidates.into_iter().map(|c| c.value).collect::<Vec<_>>()
        };
        for flag in ["-C", "-C="] {
            assert_eq!(values(&["vp", flag]), [format!("{flag}team web{MAIN_SEPARATOR}")]);
        }
        assert_eq!(values(&["vpr", "-C", "team web", "task", "fi"]), ["file.js", "file.ts"]);
        assert_eq!(values(&["vp", "-Cteam web", "exec", "bin", "fi"]), ["file.js", "file.ts"]);
        assert_eq!(
            values(&["vpr", "-C", "team web", "task", "--filter", "fi"]),
            ["file.js", "file.ts"]
        );
        assert!(values(&["vp", "-Cmissing", "build", "te"]).is_empty());
        assert!(values(&["vp", "run", "team"]).is_empty());
        assert!(values(&["vp", "env", "team"]).is_empty());
        let mut response = Response {
            effective_cwd: Some(temp.path().join("team web")),
            path_request: Some(PathRequest {
                mode: PathMode::FilesWithExtensions(&[".ts"]),
                flag_prefix: "--file=".into(),
            }),
            ..Response::default()
        };
        enumerate(&mut response, "--file=f", false);
        assert_eq!(response.candidates.len(), 1);
        assert_eq!(response.candidates[0].value, "--file=file.ts");
    }

    #[test]
    fn quoted_tilde_stays_literal() {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("~/literal")).unwrap();
        fs::create_dir_all(temp.path().join("home/expanded")).unwrap();
        vp_shared::EnvConfig::with_vars(
            [("HOME", temp.path().join("home")), ("USERPROFILE", temp.path().join("home"))],
            |_| {
                for (literal, dir) in [(true, "literal"), (false, "expanded")] {
                    let mut response = Response {
                        effective_cwd: Some(temp.path().to_owned()),
                        path_request: Some(PathRequest {
                            mode: PathMode::DirsOnly,
                            flag_prefix: String::new(),
                        }),
                        ..Response::default()
                    };
                    enumerate(&mut response, "~/", literal);
                    assert_eq!(response.candidates[0].value, format!("~/{dir}{MAIN_SEPARATOR}"));
                    assert!(response.no_space);
                }
            },
        );
    }
}
