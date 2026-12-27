#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use clap::ValueHint;
use vt_path::AbsolutePath;

use super::{
    engine::{Candidate, CandidateKind, PathMode, Response},
    request::{Request, WINDOWS_SUFFIXES, executable_stem},
};
use crate::commands::{
    env::{
        EnvSpecs,
        bin_config::BinConfig,
        config::{SYSTEM_DEFAULT, installed_node_versions},
    },
    vpx::{self, OptionKind, OptionScope},
    vpx_script,
};

fn value(name: impl Into<String>, description: Option<&str>) -> Candidate {
    Candidate {
        value: name.into(),
        description: description.map(str::to_owned),
        kind: CandidateKind::Value,
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && !name.chars().any(char::is_control)
}

pub(super) fn packages(cwd: &AbsolutePath, prefix: &str, flag: &str) -> Vec<Candidate> {
    let Ok(graph) = vt_workspace::discover_package_graph(cwd) else { return Vec::new() };
    let names: BTreeSet<_> = graph
        .node_weights()
        .map(|p| p.package_json.name.as_str())
        .filter(|name| valid_name(name) && name.starts_with(prefix))
        .collect();
    names.into_iter().map(|name| value(format!("{flag}{name}"), None)).collect()
}

pub(super) fn dependencies(cwd: &AbsolutePath, prefix: &str) -> Vec<Candidate> {
    let Ok(package) = vt_workspace::find_package_root(cwd) else { return Vec::new() };
    let bytes = package.package_json.content();
    let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(
        bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
    ) else {
        return Vec::new();
    };
    let mut names = BTreeMap::new();
    for (section, label) in [
        ("dependencies", "dependency"),
        ("devDependencies", "devDependency"),
        ("optionalDependencies", "optionalDependency"),
        ("peerDependencies", "peerDependency"),
    ] {
        if let Some(deps) = manifest[section].as_object() {
            for name in deps.keys().filter(|name| valid_name(name) && name.starts_with(prefix)) {
                names.entry(name).or_insert(label);
            }
        }
    }
    names.into_iter().map(|(name, label)| value(name, Some(label))).collect()
}

fn executable(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && vpx_script::is_executable(&m))
}

fn windows_local_bin(file: &str) -> Option<&str> {
    let (name, ext) = file.rsplit_once('.')?;
    ext.eq_ignore_ascii_case("cmd").then_some(name)
}

fn bin_name<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    (valid_name(name)
        && name.starts_with(prefix)
        && !name.starts_with('.')
        && !["vp", "vpr", "vpx"].iter().any(|shim| name.eq_ignore_ascii_case(shim)))
    .then_some(name)
}

pub(super) fn binaries(cwd: &AbsolutePath, prefix: &str) -> Vec<Candidate> {
    let mut names = BTreeMap::new();
    for dir in std::iter::successors(Some(cwd), |dir| dir.parent()) {
        let Ok(entries) = fs::read_dir(dir.join("node_modules/.bin")) else { continue };
        for entry in entries.flatten() {
            let Ok(file) = entry.file_name().into_string() else { continue };
            let name = if cfg!(windows) { windows_local_bin(&file) } else { Some(file.as_str()) };
            if let Some(name) = name.and_then(|name| bin_name(name, prefix))
                && executable(&entry.path())
            {
                names.insert(name.to_owned(), "local binary");
            }
        }
    }
    // The public bin directory also contains internal shims and foreign files.
    // Look up only launchers owned by a matching package config.
    if let Ok(dir) = BinConfig::bins_dir()
        && let Ok(entries) = fs::read_dir(dir)
    {
        let bin = &vp_shared::EnvConfig::get().dirs.bin;
        for entry in entries.flatten() {
            let Ok(file) = entry.file_name().into_string() else { continue };
            let Some(key) = file.strip_suffix(".json") else { continue };
            let name = if cfg!(windows) { executable_stem(key) } else { key };
            let Some(name) = bin_name(name, prefix) else { continue };
            if names.contains_key(name) || !entry.path().is_file() {
                continue;
            }
            let Ok(Some(config)) = BinConfig::load_sync(key) else { continue };
            if config.name != key || config.package.is_empty() {
                continue;
            }
            let launcher = bin.join(key);
            if executable(launcher.as_path())
                || (cfg!(windows)
                    && WINDOWS_SUFFIXES
                        .iter()
                        .any(|suffix| executable(bin.join(format!("{key}.{suffix}")).as_path())))
            {
                names.insert(name.to_owned(), "global binary");
            }
        }
    }
    names.into_iter().map(|(name, label)| value(name, Some(label))).collect()
}

pub(super) fn scopes(prefix: &str) -> impl Iterator<Item = Candidate> {
    ["node".to_owned(), "pm".to_owned()]
        .into_iter()
        .chain(vp_pm_cli::PackageManagerType::ALL.map(|pm| pm.to_string()))
        .filter(move |s| s.starts_with(prefix))
        .map(|s| value(s, None))
}

pub(super) fn versions(cmd: &clap::Command, words: &[String], prefix: &str) -> Vec<Candidate> {
    // Let Clap consume option values (notably pin --target) before checking the specs.
    let Ok(mut args) = cmd.clone().ignore_errors(true).try_get_matches_from(words) else {
        return Vec::new();
    };
    let command = cmd.get_name();
    // A delegated command can request this provider without defining env flags.
    let enabled = |id| matches!(args.try_get_one::<bool>(id), Ok(Some(true)));
    let clearing = match command {
        "use" | "default" => enabled("unset"),
        "pin" => enabled("unpin"),
        _ => false,
    };
    let Some(positional) = cmd.get_positionals().next() else { return Vec::new() };
    let specs: Vec<_> =
        args.remove_many::<String>(positional.get_id().as_str()).into_iter().flatten().collect();
    let scopes = scopes(prefix);
    if clearing {
        return if specs.is_empty() { scopes.collect() } else { Vec::new() };
    }
    let Ok(parsed) = EnvSpecs::parse(&specs) else { return Vec::new() };
    if parsed.node.is_some() {
        return Vec::new();
    }
    let qualifier = if prefix.starts_with("node@") { "node@" } else { "" };
    let mut names = installed_node_versions();
    names.retain(|name| valid_name(name) && js_semver::Version::parse(name).is_ok());
    names.reverse();
    if matches!(command, "use" | "pin" | "default") {
        names.extend(["lts".into(), "latest".into()]);
    }
    if command == "default" {
        names.push(SYSTEM_DEFAULT.into());
    }
    let mut candidates: Vec<_> = names
        .into_iter()
        .map(|name| format!("{qualifier}{name}"))
        .filter(|name| name.starts_with(prefix))
        .map(|name| value(name, None))
        .collect();
    if specs.is_empty() && matches!(command, "use" | "default" | "install") {
        candidates.extend(scopes);
    }
    candidates
}

pub(super) fn explicit_path(prefix: &str) -> bool {
    vpx_script::is_explicit_path(prefix)
        || matches!(prefix, "." | "..")
        || prefix.starts_with(['~', '\\'])
        || matches!(prefix.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

pub(super) fn vpx(request: &Request, response: &mut Response) {
    let Some(cwd) = request.cwd.get() else { return };
    let prefix = request.current();
    let (flags, mut args) = vpx::parse_options(&request.words[1..request.words.len() - 1]);
    if flags.help || flags.version {
        return;
    }
    let package = flags.package_mode();
    let node_options = !package && !args.is_empty();
    let script = flags.tsconfig.is_some() || node_options;
    let mut options = true;
    let mut entry = true;
    while let Some(arg) = args.first() {
        if let [last] = args
            && let Some(hint) = OptionKind::parse(last).and_then(OptionKind::value_hint)
        {
            if !package && hint == ValueHint::FilePath {
                response.paths(PathMode::Any, "");
            }
            return;
        }
        if !package && arg == "--" {
            args = &args[1..];
            options = false;
            break;
        }
        if package {
            break;
        }
        let Some(width) = vpx_script::option_width(arg, args.get(1).map(String::as_str)) else {
            break;
        };
        if width > args.len() {
            return;
        }
        entry &= !vpx_script::without_entry(arg);
        args = &args[width..];
    }
    if !args.is_empty() || !entry {
        response.paths(PathMode::Any, "");
        return;
    }
    if options && prefix.starts_with('-') {
        if !package
            && let Some((name, _)) = prefix.split_once('=')
            && OptionKind::parse(name).and_then(OptionKind::value_hint) == Some(ValueHint::FilePath)
        {
            response.paths(PathMode::Any, &prefix[..=name.len()]);
            return;
        }
        for opt in vpx::OPTIONS {
            if (node_options && !opt.allowed_after_node_options)
                || (package && opt.scope == OptionScope::ScriptOnly)
                || (script && opt.scope == OptionScope::PackageOnly)
            {
                continue;
            }
            for name in opt.names.iter().filter(|name| name.starts_with(prefix)) {
                response.candidates.push(Candidate {
                    value: (*name).into(),
                    description: None,
                    kind: CandidateKind::Option,
                });
            }
        }
        return;
    }
    if !script {
        if explicit_path(prefix) {
            response.paths(PathMode::Any, "");
            return;
        }
        response.candidates = binaries(cwd, prefix);
    }
    if !package {
        response.paths(PathMode::FilesWithExtensions(vpx_script::SCRIPT_EXTENSIONS), "");
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use vp_js_runtime::{JsRuntime, JsRuntimeType};
    use vp_shared::{EnvConfig, env_vars};
    use vt_path::AbsolutePathBuf;

    use crate::{
        commands::{env::bin_config::BinConfig, vpx_script},
        completion::{
            engine::{self, CandidateKind, PathMode, Response},
            path,
            request::Request,
        },
    };

    fn project(test: impl FnOnce(&Path)) {
        let root = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        EnvConfig::with_vars(
            [
                (env_vars::VP_HOME, home.path().as_os_str()),
                (env_vars::VP_SELF_SETUP_NO_MODIFY_PATH, "1".as_ref()),
            ],
            |_| test(root.path()),
        );
    }

    fn complete(root: &Path, words: &[&str]) -> Response {
        let req = Request::new(
            words.iter().map(|w| (*w).into()).collect(),
            words.len() - 1,
            AbsolutePathBuf::new(root.to_owned()).unwrap(),
        )
        .unwrap();
        let mut response = engine::complete(&req);
        path::enumerate(&mut response, req.current(), false);
        response
    }

    fn values(root: &Path, words: &[&str]) -> Vec<String> {
        complete(root, words)
            .candidates
            .into_iter()
            .filter(|c| c.kind != CandidateKind::Option)
            .map(|c| c.value)
            .collect()
    }

    fn executable(path: &Path) {
        #[cfg(windows)]
        let path =
            &path.with_file_name(format!("{}.cmd", path.file_name().unwrap().to_str().unwrap()));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn vpx_completes_flags_only_before_the_target() {
        project(|root| {
            let options = complete(root, &["vpx", "-"]);
            for flag in [
                "-p",
                "--package",
                "-c",
                "--shell-mode",
                "-s",
                "--silent",
                "--watch",
                "--tsconfig",
                "-v",
                "--version",
                "-h",
                "--help",
            ] {
                assert!(options.candidates.iter().any(|c| c.value == flag), "{flag}");
            }
            assert!(complete(root, &["vpx", "--watch", "--pac"]).candidates.is_empty());
            for prefix in ["-", "--ts"] {
                let options = complete(root, &["vpx", "--watch", prefix]);
                assert_eq!(
                    options.candidates.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(),
                    ["--tsconfig"]
                );
            }
            fs::write(root.join("tsconfig.json"), "{}").unwrap();
            assert_eq!(values(root, &["vpx", "--tsconfig", "ts"]), ["tsconfig.json"]);
            assert_eq!(values(root, &["vpx", "--watch", "--tsconfig", "ts"]), ["tsconfig.json"]);
            for args in [
                &["vpx", "--tsconfig=a.json", "--pac"][..],
                &["vpx", "-p", "pkg", "--ts"],
                &["vpx", "-c", "--tsconfig=ts"],
                &["vpx", "-p", "pkg", "--tsconfig", "ts"],
            ] {
                assert!(complete(root, args).candidates.is_empty(), "{args:?}");
            }
            assert_eq!(
                values(root, &["vpx", "--watch", "--tsconfig=ts"]),
                ["--tsconfig=tsconfig.json"]
            );
            for args in [
                &["vpx", "tool", "--wa"][..],
                &["vpx", "-p", "pkg", "tool", "--wa"],
                &["vpx", "--watch", "./script.ts", "--wa"],
                &["vpx", "--", "tool", "--wa"],
            ] {
                let forwarded = complete(root, args);
                assert!(forwarded.candidates.is_empty(), "{args:?}");
                assert!(matches!(forwarded.path_request.unwrap().mode, PathMode::Any));
            }
        });
    }

    #[test]
    fn vpx_combines_bins_and_scripts_unless_the_target_is_explicit() {
        project(|root| {
            fs::create_dir(root.join("scripts")).unwrap();
            for file in ["scripts/seed.ts", "seed.ts", "deploy.sh", "seed.jsx"] {
                fs::write(root.join(file), "").unwrap();
            }
            executable(&root.join("node_modules/.bin/seed"));
            executable(&root.join("node_modules/.bin/seed.ts"));
            let mixed = complete(root, &["vpx", "s"]);
            assert!(mixed.no_space);
            assert_eq!(mixed.candidates.len(), 4);
            assert_eq!(values(root, &["vpx", "./dep"]), ["./deploy.sh"]);
            assert_eq!(values(root, &["vpx", "./scripts/se"]), ["./scripts/seed.ts"]);
            for prefix in [".", "..", "../", "/", "~", "\\", "C:\\", "C:/"] {
                assert!(matches!(
                    complete(root, &["vpx", prefix]).path_request.unwrap().mode,
                    PathMode::Any
                ));
            }
            let scoped = complete(root, &["vpx", "@scope/pkg"]);
            assert!(!matches!(scoped.path_request.map(|p| p.mode), Some(PathMode::Any)));
            assert_eq!(values(root, &["vpx", "--package=pkg", "see"]), ["seed", "seed.ts"]);
            assert!(values(root, &["vpx", "-p", "see"]).is_empty());
        });
    }

    #[test]
    fn vpx_respects_node_and_watcher_option_boundaries() {
        project(|root| {
            executable(&root.join("node_modules/.bin/seed"));
            fs::write(root.join("seed.sh"), "").unwrap();
            let table = vpx_script::shared_table();
            for ext in table["scriptExtensions"].as_array().unwrap() {
                fs::write(root.join(format!("seed{}", ext.as_str().unwrap())), "").unwrap();
            }
            for opts in [
                &["-C", "dev"][..],
                &["--watch"],
                &["--inspect"],
                &["--tsconfig", "a.json"],
                &["-r", "a.cjs", "-C", "dev", "--watch"],
                &["--watch", "--exclude", "a.ts"],
                &["--redirect_warnings", "a.ts"],
                &["--experimental-config-file"],
                &["--import=foo"],
                &["--"],
                &["--tsconfig=a.json"],
            ] {
                let args = [&["vpx"][..], opts, &["see"]].concat();
                let names = values(root, &args);
                assert_eq!(
                    names.len(),
                    table["scriptExtensions"].as_array().unwrap().len(),
                    "{args:?}"
                );
                assert!(!names.iter().any(|s| s == "seed" || s == "seed.sh"));
            }
            for args in [
                &["vpx", "--eval", "1", "see"][..],
                &["vpx", "--run=check", "see"],
                &["vpx", "--no-warnings", "-p", "1", "see"],
            ] {
                assert!(
                    matches!(complete(root, args).path_request.unwrap().mode, PathMode::Any),
                    "{args:?}"
                );
            }
            assert!(values(root, &["vpx", "-C", "see"]).is_empty());
            assert!(values(root, &["vpx", "--watch", "./seed.sh"]).is_empty());
        });
    }

    #[test]
    fn prefers_provider_values_until_an_option_is_started() {
        project(|root| {
            fs::write(root.join("package.json"), r#"{"dependencies":{"lib":"1"}}"#).unwrap();
            executable(&root.join("node_modules/.bin/tool"));
            for (command, expected) in [
                (&["vp", "exec"][..], "tool"),
                (&["vp", "remove"], "lib"),
                (&["vp", "env", "use"], "lts"),
            ] {
                let candidates = complete(root, &[command, &[""]].concat()).candidates;
                assert!(candidates.iter().any(|c| c.value == expected), "{command:?}");
                assert!(candidates.iter().all(|c| c.kind != CandidateKind::Option), "{command:?}");
                let options = complete(root, &[command, &["-"]].concat()).candidates;
                assert!(options.iter().any(|c| c.kind == CandidateKind::Option), "{command:?}");
            }
        });
    }

    #[test]
    fn workspace_selectors_use_the_graph_and_preserve_attached_prefixes() {
        project(|root| {
            fs::write(
                root.join("package.json"),
                r#"{"name":"root","workspaces":["apps/*","!apps/skip"]}"#,
            )
            .unwrap();
            for (dir, name) in [("web", "@scope/web"), ("skip", "@scope/skipped")] {
                fs::create_dir_all(root.join("apps").join(dir)).unwrap();
                fs::write(
                    root.join("apps").join(dir).join("package.json"),
                    format!(r#"{{"name":"{name}"}}"#),
                )
                .unwrap();
            }
            for cmd in ["run", "exec"] {
                assert_eq!(
                    values(root, &["vp", cmd, "--filter", "root", "-F@"]),
                    ["-F@scope/web"],
                    "{cmd}"
                );
                assert_eq!(values(root, &["vp", cmd, "-F", "@"]), ["@scope/web"]);
            }
            assert!(values(root, &["vp", "add", "-F", "@"]).is_empty());
            for cmd in
                ["run", "exec", "install", "add", "remove", "update", "why", "outdated", "list"]
            {
                assert_eq!(values(root, &["vp", cmd, "--filter=@"]), ["--filter=@scope/web"]);
                assert_eq!(
                    values(root, &["vp", cmd, "--filter", "root", "--filter", "@"]),
                    ["@scope/web"],
                    "{cmd}"
                );
            }
            assert_eq!(values(root, &["vp", "pm", "list", "--filter", "@"]), ["@scope/web"]);
            assert_eq!(
                values(root, &["vp", "exec", "--resume-from=@"]),
                ["--resume-from=@scope/web"]
            );
            assert!(values(root, &["vp", "-Cmissing", "run", "--filter", "@"]).is_empty());
            assert!(values(root, &["vp", "run", "target", "--filter", "@"]).is_empty());
            assert!(values(root, &["vp", "env", "use", "--filter=@"]).is_empty());
        });
    }

    #[test]
    fn dependency_names_and_categories_are_local_to_the_nearest_manifest() {
        project(|root| {
            fs::write(
                root.join("package.json"),
                r#"{"name":"root","workspaces":["apps/*"],"dependencies":{"other":"1"}}"#,
            )
            .unwrap();
            fs::create_dir_all(root.join("apps/web/src")).unwrap();
            fs::write(root.join("apps/web/package.json"), r#"{
                "name":"web","dependencies":{"alpha":"https://private.example","":"", "-bad":"1","bad\nname":"1"},
                "devDependencies":{"alpha":"2","beta":"file:../local"},
                "optionalDependencies":{"gamma":"workspace:*"},"peerDependencies":{"@scope/delta":"^3"}
            }"#).unwrap();
            for cmd in ["remove", "rm", "un", "uninstall", "why", "outdated", "update", "up"] {
                let words = vec!["vp", "-C", "apps/web/src", cmd, ""];
                let response = complete(root, &words);
                let mut result = response
                    .candidates
                    .iter()
                    .filter(|c| c.kind == CandidateKind::Value)
                    .map(|c| (c.value.as_str(), c.description.as_deref().unwrap()))
                    .collect::<Vec<_>>();
                result.sort_unstable();
                assert_eq!(
                    result,
                    [
                        ("@scope/delta", "peerDependency"),
                        ("alpha", "dependency"),
                        ("beta", "devDependency"),
                        ("gamma", "optionalDependency")
                    ],
                    "{words:?}"
                );
            }
            assert_eq!(values(root, &["vp", "-Capps/web", "rm", "alpha", "@"]), ["@scope/delta"]);
            assert!(values(root, &["vp", "-Cmissing", "remove", "oth"]).is_empty());
        });
    }

    #[test]
    fn only_executable_local_and_configured_global_bins_are_suggested() {
        project(|root| {
            let local = root.join("app/node_modules/.bin");
            let global = &EnvConfig::get().dirs.bin;
            for name in ["tool-local", "tool-both", ".hidden", "vp", "vpx", "vpr"] {
                executable(&local.join(name));
            }
            executable(&root.join("node_modules/.bin/tool-parent"));
            fs::create_dir(local.join("tool-directory")).unwrap();
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink("missing", local.join("tool-broken")).unwrap();
                fs::write(local.join("tool-data"), "").unwrap();
            }
            for name in ["tool-global", "tool-both", "tool-stale"] {
                BinConfig::new(name.into(), "pkg".into(), "private".into(), "22".into())
                    .save_sync()
                    .unwrap();
            }
            for name in ["tool-global", "tool-both", "tool-unknown"] {
                executable(global.join(name).as_path());
            }
            let response = complete(root, &["vp", "-Capp", "exec", ""]);
            assert!(response.candidates.iter().any(
                |c| c.value == "tool-both" && c.description.as_deref() == Some("local binary")
            ));
            let mut names = response
                .candidates
                .iter()
                .filter(|c| c.kind == CandidateKind::Value)
                .map(|c| c.value.as_str())
                .collect::<Vec<_>>();
            names.sort_unstable();
            assert_eq!(names, ["tool-both", "tool-global", "tool-local", "tool-parent"]);
            assert_eq!(values(root, &["vpx", "tool-g"]), ["tool-global"]);
            assert!(values(root, &["vp", "exec", "target", "tool-g"]).is_empty());
        });
    }

    #[test]
    fn windows_launcher_suffixes_are_case_insensitive() {
        use crate::completion::request::executable_stem;
        for filename in ["tool.ExE", "tool.CMD", "tool.bAt", "tool.pS1"] {
            assert_eq!(executable_stem(filename), "tool");
        }
        assert_eq!(executable_stem("tool.js"), "tool.js");
        assert_eq!(super::windows_local_bin("tool.js.CmD"), Some("tool.js"));
        for file in ["tool", "tool.exe", "tool.bat", "tool.ps1"] {
            assert_eq!(super::windows_local_bin(file), None);
        }
    }

    #[test]
    fn paths_in_wrapper_arguments_follow_the_selected_directory() {
        project(|root| {
            fs::create_dir(root.join("app")).unwrap();
            fs::write(root.join("app/file.txt"), "").unwrap();
            for args in [
                &["vp", "-Capp", "exec", "./fi"][..],
                &["vp", "-Capp", "exec", "tool", "./fi"],
                &["vp", "-Capp", "run", "task", "./fi"],
                &["vp", "-Capp", "env", "exec", "--node", "22", "tool", "./fi"],
                &["vp", "-Capp", "env", "run", "./fi"],
            ] {
                assert_eq!(values(root, args), ["./file.txt"], "{args:?}");
            }
        });
    }

    #[test]
    fn node_versions_are_semantic_and_aliases_are_command_specific() {
        project(|root| {
            let dir = JsRuntime::managed_dir(JsRuntimeType::Node);
            for version in ["22.9.0", "22.12.0", "9.9.9", "junk"] {
                fs::create_dir_all(dir.join(version)).unwrap();
            }
            for cmd in ["use", "pin", "default", "uninstall"] {
                assert_eq!(
                    values(root, &["vp", "env", cmd, "node@2"]),
                    ["node@22.12.0", "node@22.9.0"]
                );
                let versions = values(root, &["vp", "env", cmd, ""]);
                assert_eq!(&versions[..3], ["22.12.0", "22.9.0", "9.9.9"]);
                assert_eq!(versions.contains(&"system".into()), cmd == "default");
                for alias in ["lts", "latest"] {
                    assert_eq!(versions.contains(&alias.into()), cmd != "uninstall");
                }
                assert!(!versions.contains(&"junk".into()));
            }
            for cmd in ["use", "default", "install"] {
                assert_eq!(values(root, &["vp", "env", cmd, "pn"]), ["pnpm"]);
                assert_eq!(values(root, &["vp", "env", cmd, "no"]), ["node"]);
                assert!(values(root, &["vp", "env", cmd, "pm", "2"]).is_empty());
            }
            for cmd in ["use", "default", "pin", "uninstall", "install"] {
                assert!(values(root, &["vp", "env", cmd, "22", "l"]).is_empty());
                assert!(values(root, &["vp", "env", cmd, "node@22", "2"]).is_empty());
                assert_eq!(values(root, &["vp", "env", cmd, "pnpm@10", "22.1"]), ["22.12.0"]);
            }
            assert_eq!(
                values(root, &["vp", "env", "pin", "--target", "node-version", "lt"]),
                ["lts"]
            );
            assert!(values(root, &["vp", "env", "install", "sys"]).is_empty());
            for (cmd, flag) in [("use", "--unset"), ("default", "--unset"), ("pin", "--unpin")] {
                assert!(values(root, &["vp", "env", cmd, flag, "l"]).is_empty());
                assert_eq!(values(root, &["vp", "env", cmd, flag, "pn"]), ["pnpm"]);
                assert!(values(root, &["vp", "env", cmd, flag, "node", "pn"]).is_empty());
            }
        });
    }

    #[test]
    fn env_scopes_are_only_offered_for_scope_arguments() {
        project(|root| {
            for cmd in [
                "current",
                "on",
                "off",
                "list",
                "ls",
                "list-remote",
                "doctor",
                "print",
                "clean",
                "unpin",
            ] {
                let mut scopes = values(root, &["vp", "env", cmd, ""]);
                scopes.sort_unstable();
                assert_eq!(scopes, ["bun", "node", "npm", "pm", "pnpm", "yarn"], "{cmd}");
            }
            assert!(values(root, &["vp", "env", "list-remote", "node", "p"]).is_empty());
            assert!(values(root, &["vp", "env", "which", "pm"]).is_empty());
        });
    }
}
