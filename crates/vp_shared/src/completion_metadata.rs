//! Command annotations and the binding's versioned CLI completion payload.
#![warn(clippy::print_stdout, clippy::print_stderr)]

use serde::{Deserialize, Serialize, de::IntoDeserializer};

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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CliMetadata {
    pub commands: Vec<CommandMetadata>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CommandMetadata {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subcommands: Vec<Self>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<OptionMetadata>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positionals: Vec<PositionalMetadata>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ValueMode {
    #[default]
    None,
    Required,
    Optional,
}

impl ValueMode {
    fn is_none(&self) -> bool {
        *self == Self::None
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PathHint {
    DirPath,
    FilePath,
    AnyPath,
}

// Serde also accepts {"variant": null} for a unit variant. The wire format
// only allows strings, and only omitted fields get their defaults.
fn string_enum<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    T::deserialize(String::deserialize(deserializer)?.into_deserializer())
}

fn completion_provider<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<CompletionProvider>, D::Error> {
    string_enum(deserializer).map(Some)
}

fn path_hint<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PathHint>, D::Error> {
    string_enum(deserializer).map(Some)
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct OptionMetadata {
    pub flags: Vec<String>,
    #[serde(default, deserialize_with = "string_enum", skip_serializing_if = "ValueMode::is_none")]
    pub value_mode: ValueMode,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeatable: bool,
    #[serde(default, deserialize_with = "path_hint", skip_serializing_if = "Option::is_none")]
    pub value_hint: Option<PathHint>,
    #[serde(
        default,
        deserialize_with = "completion_provider",
        skip_serializing_if = "Option::is_none"
    )]
    pub provider: Option<CompletionProvider>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub possible_values: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PositionalMetadata {
    pub name: String,
    #[serde(default, deserialize_with = "path_hint", skip_serializing_if = "Option::is_none")]
    pub value_hint: Option<PathHint>,
    #[serde(
        default,
        deserialize_with = "completion_provider",
        skip_serializing_if = "Option::is_none"
    )]
    pub provider: Option<CompletionProvider>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multiple: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub last: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub trailing: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}
