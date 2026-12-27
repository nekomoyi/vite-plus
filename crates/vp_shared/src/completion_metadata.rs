//! Command and argument annotations shared by both CLIs.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandOwnership {
    Delegated,
    ExternalTool,
    GlobalOnly,
}

#[cfg(feature = "completion-clap")]
impl clap::builder::CommandExt for CommandOwnership {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompletionProvider {
    Packages,
    Dependencies,
    Tasks,
    Bins,
    EnvScopes,
    EnvVersions,
}

#[cfg(feature = "completion-clap")]
impl clap::builder::ArgExt for CompletionProvider {}
