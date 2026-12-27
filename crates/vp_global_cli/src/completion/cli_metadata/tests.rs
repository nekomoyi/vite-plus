use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};
use vp_shared::{EnvConfig, env_vars};
use vt_path::AbsolutePathBuf;

use crate::completion::{
    engine::{self, PathMode, Response},
    request::Request,
};

fn install(root: &Path, commands: Value) -> PathBuf {
    install_version(root, commands, "1.2.3")
}

fn install_version(root: &Path, commands: Value, version: &str) -> PathBuf {
    let package = root.join("node_modules/vite-plus");
    let dist = package.join("dist");
    fs::create_dir_all(dist.join("completion")).unwrap();
    fs::write(
        package.join("package.json"),
        json!({"name":"vite-plus","version":version}).to_string(),
    )
    .unwrap();
    fs::write(dist.join("bin.js"), "throw Error('must not run')").unwrap();
    let file = dist.join("completion/cli.json");
    fs::write(
        &file,
        json!({"schemaVersion":1,"vitePlusVersion":version,"commands":commands}).to_string(),
    )
    .unwrap();
    file
}

fn complete(root: &Path, args: &[&str]) -> Response {
    let request = Request::new(
        args.iter().map(|s| (*s).into()).collect(),
        args.len() - 1,
        AbsolutePathBuf::new(root.into()).unwrap(),
    )
    .unwrap();
    engine::complete(&request)
}

fn values(root: &Path, args: &[&str]) -> Vec<String> {
    complete(root, args).candidates.into_iter().map(|c| c.value).collect()
}

#[test]
fn selects_the_effective_project_and_never_borrows_global_metadata() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let global = tempfile::tempdir().unwrap();
    let commands = |flag: &str| json!([{"name":"run","options":[{"flags":[flag]}]}]);
    let file =
        install(global.path(), json!([{"name":"create","options":[{"flags":["--global-only"]}]}]));
    let dist = file.parent().unwrap().parent().unwrap();
    EnvConfig::with_vars([(env_vars::VP_GLOBAL_CLI_JS_SCRIPTS_DIR, dist.as_os_str())], |_| {
        assert_eq!(values(root, &["vp", "create", "--global"]), ["--global-only"]);
        let local = install(root, commands("--local-only"));
        assert!(values(root, &["vp", "run", "--fil"]).is_empty());
        install(&root.join("app"), commands("--app-only"));
        assert_eq!(values(root, &["vp", "run", "--local"]), ["--local-only"]);
        assert_eq!(values(root, &["vp", "-C", "app", "run", "--app"]), ["--app-only"]);
        assert!(values(root, &["vp", "-C", "missing", "run", "--local"]).is_empty());
        fs::remove_file(local).unwrap();
        assert!(values(root, &["vp", "create", "--global"]).is_empty());
        assert_eq!(values(root, &["vpr", "--fil"]), ["--filter"]);
    });
}

#[test]
fn migrate_follows_launcher_escalation_only_for_global_invocations() {
    let global = tempfile::tempdir().unwrap();
    let flags = |flag: &str| json!([{"name":"migrate","options":[{"flags":[flag]}]}]);
    let file = install(global.path(), flags("--from-global"));
    let dist = file.parent().unwrap().parent().unwrap();
    EnvConfig::with_vars([(env_vars::VP_GLOBAL_CLI_JS_SCRIPTS_DIR, dist.as_os_str())], |_| {
        let current = env!("CARGO_PKG_VERSION");
        for (version, expected) in [
            ("0.0.0", "--from-global"),
            (current, "--from-local"),
            (
                "999.0.0",
                if current.starts_with("0.0.0-") { "--from-global" } else { "--from-local" },
            ),
        ] {
            let project = tempfile::tempdir().unwrap();
            let root = project.path();
            install_version(root, flags("--from-local"), version);
            assert_eq!(values(root, &["vp", "migrate", "--from"]), [expected], "{version}");
            assert_eq!(
                values(root, &["node_modules/.bin/vp", "migrate", "--from"]),
                ["--from-local"]
            );
        }
    });
}

fn declarations() -> Value {
    let dir = |flag: &str| json!({"flags":[flag],"valueMode":"required","valueHint":"dirPath"});
    let filter = json!({"flags":["--filter"],"valueMode":"required","provider":"packages"});
    let args = json!({"name":"args","multiple":true,"trailing":true});
    json!([
        {"name":"create","options":[dir("--directory")],"positionals":[{"name":"template","valueHint":"anyPath"}]},
        {"name":"migrate","options":[{"flags":["--strict"]}],"positionals":[{"name":"path","valueHint":"dirPath"}]},
        {"name":"config","options":[dir("--hooks-dir")]},
        {"name":"hooks","subcommands":[{"name":"enable","options":[dir("--hooks-dir"),{"flags":["--replace-husky"]}]}]},
        {"name":"staged","options":[dir("--cwd")]},
        {"name":"check","options":[{"flags":["--fix"]}],"positionals":[{"name":"paths","valueHint":"filePath","multiple":true,"trailing":true}]},
        {"name":"cache","subcommands":[{"name":"clean"}]},
        {"name":"run","options":[filter,{"flags":["--log"],"valueMode":"required","possibleValues":["grouped"]}],
            "positionals":[{"name":"task","provider":"tasks"},args]},
        {"name":"exec","options":[filter,{"flags":["--resume-from"],"valueMode":"required","provider":"packages"}],
            "positionals":[{"name":"bin","provider":"bins"},args]}
    ])
}

#[test]
fn prefers_native_paths_until_an_option_is_started() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    install_version(root, declarations(), env!("CARGO_PKG_VERSION"));
    for (cmd, flag) in [("create", "--directory"), ("migrate", "--strict"), ("check", "--fix")] {
        let response = complete(root, &["vp", cmd, ""]);
        assert!(response.candidates.is_empty(), "{cmd}");
        assert!(response.path_request.is_some(), "{cmd}");
        assert!(values(root, &["vp", cmd, "-"]).iter().any(|v| v == flag), "{cmd}");
    }
}

#[test]
fn completes_binding_options_paths_and_subcommands() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    install_version(root, declarations(), env!("CARGO_PKG_VERSION"));
    for (args, expected) in [
        (&["vp", "create", "--dir"][..], "--directory"),
        (&["node_modules/.bin/vp", "create", "--dir"], "--directory"),
        (&["node_modules/.bin/vp", "help", "cre"], "create"),
        (&["vp", "migrate", "--str"], "--strict"),
        (&["vp", "config", "--hooks-"], "--hooks-dir"),
        (&["vp", "hooks", "en"], "enable"),
        (&["vp", "hooks", "enable", "--replace"], "--replace-husky"),
        (&["vp", "staged", "--cw"], "--cwd"),
        (&["vp", "check", "--fix"], "--fix"),
        (&["vp", "cache", "cl"], "clean"),
        (&["vp", "run", "--log", "gr"], "grouped"),
        (&["vp", "exec", "--res"], "--resume-from"),
    ] {
        assert!(values(root, args).iter().any(|v| v == expected), "{args:?}");
    }
    for args in [
        &["vp", "create", "--directory", ""][..],
        &["vp", "migrate", "./"],
        &["vp", "config", "--hooks-dir", "./"],
        &["vp", "hooks", "enable", "--hooks-dir", "./"],
        &["vp", "staged", "--cwd", "./"],
    ] {
        assert!(
            matches!(complete(root, args).path_request.map(|p| p.mode), Some(PathMode::DirsOnly)),
            "{args:?}"
        );
    }
    let attached = complete(root, &["vp", "create", "--directory=./"]).path_request.unwrap();
    assert_eq!(attached.flag_prefix, "--directory=");
    assert!(matches!(attached.mode, PathMode::DirsOnly));
    assert!(values(root, &["vp", "create", "--", "--dir"]).is_empty());
}

#[test]
fn preserves_wrapper_providers_and_forwarding() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    install_version(root, declarations(), env!("CARGO_PKG_VERSION"));
    fs::write(root.join("package.json"), r#"{"name":"test-app","scripts":{"prepare-it":"true"}}"#)
        .unwrap();
    let bin = root.join("node_modules/.bin").join(if cfg!(windows) {
        "prepare-tool.cmd"
    } else {
        "prepare-tool"
    });
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(values(root, &["vp", "exec", "--resume-from", "test-"]), ["test-app"]);
    for (cmd, target) in [("run", "prepare-it"), ("exec", "prepare-tool")] {
        assert_eq!(values(root, &["vp", cmd, "--filter", "test-"]), ["test-app"]);
        assert_eq!(values(root, &["vp", cmd, "--filter", "test-app", "prep"]), [target]);
        let response = complete(root, &["vp", cmd, "--filter", "test-app", target, "--fil"]);
        assert!(response.candidates.is_empty());
        assert!(matches!(response.path_request.map(|p| p.mode), Some(PathMode::Any)));
    }
}

#[test]
fn rejects_invalid_schema_like_the_typescript_writer() {
    let project = tempfile::tempdir().unwrap();
    let file = install(project.path(), json!([]));
    let scripts = file.parent().unwrap().parent().unwrap();
    let invalid: Value = serde_json::from_str(include_str!(
        "../../../../../packages/cli/src/__tests__/fixtures/invalid-completion-metadata.json"
    ))
    .unwrap();
    for (name, source) in invalid.as_object().unwrap() {
        let mut data = source.clone();
        data["schemaVersion"] = json!(1);
        data["vitePlusVersion"] = json!("1.2.3");
        fs::write(&file, data.to_string()).unwrap();
        assert!(super::read_metadata(scripts).is_none(), "{name}");
    }
    fs::write(
        scripts.parent().unwrap().join("package.json"),
        r#"{"name":"vite-plus","version":""}"#,
    )
    .unwrap();
    fs::write(&file, json!({"schemaVersion":1,"vitePlusVersion":"","commands":[]}).to_string())
        .unwrap();
    assert!(super::read_metadata(scripts).is_none());
}

#[test]
fn rejects_invalid_declarations_before_building_clap() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let cmd = json!({"name":"run","options":[{"flags":["--local-only"]}]});
    let file = install(root, json!([cmd]));
    let valid: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    for (pointer, value) in [
        ("/schemaVersion", json!(2)),
        ("/vitePlusVersion", json!("9.9.9")),
        ("/commands", json!([cmd, cmd])),
        ("/commands/0/options/0/flags", json!(["--local-only", "--bad/flag"])),
        ("/commands/0/options/0", json!({"flags":["--local-only"],"valueMode":"many"})),
        (
            "/commands/0/options",
            json!([{"flags":["--local-only","-f"]},{"flags":["--other","-f"]}]),
        ),
        (
            "/commands/0",
            json!({"name":"run","options":cmd["options"],"positionals":[{"name":"arg","trailing":true}]}),
        ),
    ] {
        let mut invalid = valid.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        fs::write(&file, invalid.to_string()).unwrap();
        assert_eq!(values(root, &["vp", "run", "--fil"]), ["--filter"], "{invalid}");
    }
    for content in ["not json".to_owned(), format!("{}{}", valid, " ".repeat(1024 * 1024))] {
        fs::write(&file, content).unwrap();
        assert_eq!(values(root, &["vp", "run", "--fil"]), ["--filter"]);
    }
}

#[test]
fn package_declarations_replace_check_path_fallback_and_preserve_child_aliases() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    install(
        root,
        json!([
            {"name":"check","options":[{"flags":["--mode"],"valueMode":"required","possibleValues":["quick"]}]},
            {"name":"cache","subcommands":[{"name":"clean","aliases":["purge"]}]}
        ]),
    );
    assert_eq!(values(root, &["vp", "check", "--mode", "qu"]), ["quick"]);
    assert_eq!(values(root, &["vp", "cache", "pur"]), ["purge"]);
}

#[test]
fn providers_follow_declarations_on_any_delegated_command() {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fs::write(root.join("package.json"), r#"{"name":"my-app","scripts":{"prepare-it":"true"}}"#)
        .unwrap();
    install(
        root,
        json!([
            {"name":"config","options":[{"flags":["--project"],"valueMode":"required","provider":"packages"}],
             "positionals":[{"name":"target","provider":"tasks"}]},
            {"name":"hooks","subcommands":[{"name":"use","positionals":[{"name":"version","provider":"envVersions"}]}]},
            {"name":"build","options":[{"flags":["--untrusted"]}]}
        ]),
    );
    assert_eq!(values(root, &["vp", "config", "--project=my-"]), ["--project=my-app"]);
    assert_eq!(values(root, &["vp", "config", "prep"]), ["prepare-it"]);
    assert_eq!(values(root, &["vp", "hooks", "use", "lt"]), ["lts"]);
    assert!(values(root, &["vp", "build", "--untr"]).is_empty());
}
