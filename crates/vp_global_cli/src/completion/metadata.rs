//! Read only the package selected by JsExecutor. Missing local metadata never
//! triggers a second lookup in the global installation.
#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use clap::Arg;
use serde::de::DeserializeOwned;

pub(super) const MAX_METADATA_SIZE: u64 = 1024 * 1024;

pub(super) fn read_metadata<T: DeserializeOwned>(
    scripts_dir: &Path,
    file: &str,
) -> Option<(PathBuf, T)> {
    // Node resolves dependency lookups from the real package location (not pnpm's link).
    let scripts_dir = fs::canonicalize(scripts_dir).ok()?;
    let path = scripts_dir.join("completion").join(file);
    let stat = fs::metadata(&path).ok()?;
    if !stat.is_file() || stat.len() > MAX_METADATA_SIZE {
        return None;
    }
    // Remove the common header before strict payload deserialization. Serde's
    // flatten cannot be combined with deny_unknown_fields.
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let fields = data.as_object_mut()?;
    if fields.remove("schemaVersion")? != 1
        || !matches_package(
            &scripts_dir.parent()?.join("package.json"),
            "vite-plus",
            fields.remove("vitePlusVersion")?.as_str()?,
        )
    {
        return None;
    }
    Some((scripts_dir, serde_json::from_value(data).ok()?))
}

pub(super) fn matches_package(path: &Path, name: &str, version: &str) -> bool {
    let Some(package) = fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
    else {
        return false;
    };
    package["name"] == name && package["version"] == version && !version.is_empty()
}

fn valid_flag(flag: &str) -> bool {
    if let Some(name) = flag.strip_prefix("--") {
        name.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            && name.len() <= 256
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    } else {
        flag.len() == 2 && flag.starts_with('-') && flag.as_bytes()[1].is_ascii_alphanumeric()
    }
}

pub(super) fn valid_option(flags: &[String], description: &str) -> bool {
    (1..=16).contains(&flags.len())
        && flags.iter().all(|f| valid_flag(f))
        && description.len() <= 16384
}

/// Keep the dashes in the ID so option names cannot collide with positionals.
pub(super) fn option_arg(flags: &[String], description: &str) -> Arg {
    let id = flags.iter().find(|flag| flag.starts_with("--")).unwrap_or(&flags[0]);
    let mut arg = Arg::new(id.clone()).help(description.to_owned());
    for flag in flags {
        if let Some(long) = flag.strip_prefix("--") {
            arg = if arg.get_long().is_none() {
                arg.long(long.to_owned())
            } else {
                arg.visible_alias(long.to_owned())
            };
        } else {
            let short = flag.as_bytes()[1] as char;
            arg = if arg.get_short().is_none() {
                arg.short(short)
            } else {
                arg.visible_short_alias(short)
            };
        }
    }
    arg
}
