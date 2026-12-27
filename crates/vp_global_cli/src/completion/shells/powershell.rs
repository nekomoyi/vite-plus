#![warn(clippy::print_stdout, clippy::print_stderr)]

use super::{Candidate, engine::CandidateKind, path};
use crate::commands::env::setup::{
    escape_powershell_single_quoted_string, is_powershell_single_quote as single,
};
use serde_json::json;

fn double(ch: char) -> bool {
    matches!(ch, '"' | '“' | '”' | '„')
}

// CommandElements contain source extents. Decode literal syntax only, never
// evaluate a variable, subexpression or script block from the command line.
pub(super) fn unquote(raw: &str) -> String {
    let mut value = String::new();
    let mut quote = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if quote == Some('\'') {
            if !single(ch) {
                value.push(ch);
            } else if let Some(next) = chars.next_if(|c| single(*c)) {
                value.push(next);
            } else {
                quote = None;
            }
        } else if ch == '`' {
            if let Some(next) = chars.next() {
                value.push(next);
            }
        } else if quote == Some('"') && double(ch) {
            if let Some(next) = chars.next_if(|c| double(*c)) {
                value.push(next);
            } else {
                quote = None;
            }
        } else if quote.is_none() && double(ch) {
            quote = Some('"');
        } else if quote.is_none() && single(ch) {
            quote = Some('\'');
        } else {
            value.push(ch);
        }
    }
    value
}

fn insertion(value: &str, literal_tilde: bool) -> String {
    if !literal_tilde && value.chars().all(|c| c.is_alphanumeric() || "-_./:\\+~".contains(c)) {
        value.into()
    } else {
        let value = if literal_tilde {
            value.to_owned()
        } else {
            path::expand_home(value).to_string_lossy().into_owned()
        };
        format!("'{}'", escape_powershell_single_quoted_string(&value))
    }
}

pub(super) fn render(items: &[Candidate], literal_tilde: bool) -> String {
    items
        .iter()
        .map(|item| {
            let kind = match item.kind {
                CandidateKind::Command => "Command",
                CandidateKind::Option => "ParameterName",
                CandidateKind::Directory => "ProviderContainer",
                CandidateKind::File => "ProviderItem",
                CandidateKind::Value => "ParameterValue",
            };
            let help = item.description.as_deref().filter(|s| !s.is_empty()).unwrap_or(&item.value);
            json!({"text":insertion(&item.value,literal_tilde),"label":item.value,"kind":kind,"help":help})
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn powershell_literal_safe_quoting() {
        for text in [
            "a b",
            "a'b",
            "a’b",
            "$(echo hello)",
            "@org/pkg#test",
            "x;exit",
            "22.10",
            "web#test:unit",
        ] {
            assert_eq!(unquote(&insertion(text, false)), text);
        }
        assert_eq!(insertion("a’b", false), "'a’’b'");
        assert_eq!(insertion("~/literal", true), "'~/literal'");
        assert_eq!(unquote("“team web”"), "team web");
        assert_eq!(unquote("‘a’’b’"), "a’b");
        assert_eq!(unquote(r#""a""b""#), r#"a"b"#);
        assert_eq!(unquote("team` web"), "team web");
        assert_eq!(insertion("$danger", false), "'$danger'");
    }
}
