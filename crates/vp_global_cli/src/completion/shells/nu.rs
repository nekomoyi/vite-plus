#![warn(clippy::print_stdout, clippy::print_stderr)]

use super::{Candidate, engine::CandidateKind, path};
use crate::commands::env::setup;
use serde_json::json;

pub(crate) fn render_installed_hook(builtin_prefix: &str, escaped_bin_dir: &str) -> String {
    include_str!("hooks/nu.nu")
        .replace('%', builtin_prefix)
        .replace("__VP_EXE__", &format!("{escaped_bin_dir}/{}", vp_shared::VP_BINARY_NAME))
}

pub(super) fn registration(exe: &str) -> String {
    let mut hook = include_str!("hooks/nu.nu")
        .replace('%', setup::nu_completion_prefix())
        .replace("__VP_EXE__", exe);
    hook.push_str("export extern vp [...args: string@\"nu-complete vp\"]\n");
    hook
}

pub(super) fn render(items: &[Candidate], literal_tilde: bool) -> String {
    let items: Vec<_> = items
        .iter()
        .map(|item| {
            let mut record = json!({"value":item.value});
            let is_path = matches!(item.kind, CandidateKind::Directory | CandidateKind::File);
            if item.value.is_empty()
                || item.value.starts_with('#')
                || (is_path && literal_tilde)
                || (!is_path && item.value.starts_with('~'))
                || !item.value.chars().all(|c| c.is_alphanumeric() || "._-/:~+@#".contains(c))
            {
                let value = if is_path && !literal_tilde {
                    path::expand_home(&item.value).to_string_lossy().into_owned()
                } else {
                    item.value.clone()
                };
                record["value"] =
                    json!(format!("\"{}\"", setup::escape_nu_double_quoted_string(&value)));
            }
            if let Some(help) = &item.description {
                record["description"] = json!(help);
            }
            record
        })
        .collect();
    serde_json::Value::Array(items).to_string()
}

// Nu 0.115 and earlier send a buffer. Keep the raw spelling of each token,
// just like place.command, so both transports use the same quoting rules.
pub(super) fn tokenize(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut start = 0;
    let mut end_quote = String::new();
    let mut chars = line.char_indices();
    while let Some((i, ch)) = chars.next() {
        if !end_quote.is_empty() {
            if ch == '\\' && end_quote == "\"" {
                chars.next();
            } else if line[i..].starts_with(&end_quote) {
                for _ in 1..end_quote.len() {
                    chars.next();
                }
                end_quote.clear();
            }
        } else if matches!(ch, '\'' | '"' | '`') {
            let opening = &line[start..i];
            end_quote = if ch == '\''
                && let Some(hashes) = opening.strip_prefix('r')
                && hashes.chars().all(|c| c == '#')
            {
                format!("'{hashes}")
            } else {
                ch.to_string()
            };
        } else if ch.is_whitespace() || matches!(ch, '|' | ';') {
            if matches!(ch, '|' | ';' | '\n') {
                words.clear();
            } else if i > start {
                words.push(line[start..i].into());
            }
            start = i + ch.len_utf8();
        }
    }
    words.push(line[start..].into());
    words
}

pub(super) fn unquote(raw: &str) -> String {
    if raw.starts_with('-')
        && let Some((flag, val)) = raw.split_once('=')
        && !flag.contains(['\'', '"', '`'])
    {
        return format!("{flag}={}", unquote(val));
    }
    if let Some((hashes, body)) = raw.strip_prefix('r').and_then(|s| s.split_once('\''))
        && hashes.chars().all(|c| c == '#')
    {
        return body.strip_suffix(&format!("'{hashes}")).unwrap_or(body).into();
    }
    if let Some(q @ ('\'' | '"' | '`')) = raw.chars().next() {
        let body = raw[1..].strip_suffix(q).unwrap_or(&raw[1..]);
        if q == '"' {
            let mut out = String::with_capacity(body.len());
            let mut chars = body.chars();
            while let Some(ch) = chars.next() {
                if ch == '\\'
                    && let Some(next) = chars.next()
                {
                    if matches!(next, '"' | '\\') {
                        out.push(next);
                    } else {
                        out.push('\\');
                        out.push(next);
                    }
                } else {
                    out.push(ch);
                }
            }
            return out;
        }
        return body.into();
    }
    raw.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_unsafe_candidates_without_expanding_task_names() {
        let insertion = |value: &str, kind, literal| {
            let item = Candidate { value: value.into(), description: None, kind };
            let items: serde_json::Value = serde_json::from_str(&render(&[item], literal)).unwrap();
            items[0]["value"].as_str().unwrap().to_owned()
        };
        for value in ["foo (rm -rf)", "pkg; echo pwned", "#comment", "~/task", "~/my task"] {
            assert_eq!(insertion(value, CandidateKind::Value, false), format!("\"{value}\""));
        }
        for value in ["web#check:local", "@scope/pkg", "check:types", "22.10", "--filter"] {
            assert_eq!(insertion(value, CandidateKind::Value, false), value);
        }
        assert_eq!(insertion("~/literal", CandidateKind::File, true), "\"~/literal\"");
    }

    #[test]
    fn standalone_registration_respects_the_selected_nu_syntax() {
        for (version, expected) in [
            (None, "| from json"),
            (Some("0.111.0"), "| from json"),
            (Some("0.112.1"), "| %from json"),
        ] {
            vp_shared::EnvConfig::with_vars(
                [(vp_shared::env_vars::VP_NU_VERSION, version)],
                |_| {
                    let hook = registration("/tmp/nu%home/vp");
                    assert!(hook.contains(expected));
                    assert!(hook.contains("/tmp/nu%home/vp"));
                },
            );
        }
    }

    #[test]
    fn legacy_input_matches_place_command() {
        for dir in ["'team; web'", "\"team; web\"", "`team; web`", "r#'team; web'#"] {
            let mut words = tokenize(&format!("echo 'a | b'; ls | vpr -C {dir} "));
            super::super::ShellDialect::Nu.decode_words(&mut words, 3);
            assert_eq!(words, ["vpr", "-C", "team; web", ""]);
        }
        let mut words = tokenize("echo a | vp -C r##'x' | y'## run x");
        super::super::ShellDialect::Nu.decode_words(&mut words, 4);
        assert_eq!(words, ["vp", "-C", "x' | y", "run", "x"]);
        assert_eq!(unquote(r#"-C="team web""#), "-C=team web");
        assert_eq!(unquote(r#""a\\\"b""#), r#"a\"b"#);
    }
}
