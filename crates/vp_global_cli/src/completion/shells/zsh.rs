#![warn(clippy::print_stdout, clippy::print_stderr)]

use super::engine::{CandidateKind, PathMode, Response};
use std::env;

pub(super) fn files(response: &Response) -> Option<String> {
    if !response.candidates.is_empty() {
        return None;
    }
    let request = response.path_request.as_ref()?;
    let mode = match request.mode {
        PathMode::DirsOnly => "dirs",
        PathMode::Any => "any",
        PathMode::FilesWithExtensions(_) => return None,
    };
    let cwd = response.effective_cwd.as_ref()?.to_str()?;
    if cwd.contains(['\n', '\t']) {
        return None;
    }
    Some(format!("__vp_files\t{cwd}\t{mode}\t{}", request.flag_prefix))
}

fn quote(value: &str, context: &str, extglob: bool, literal_tilde: bool) -> String {
    let mut out = String::new();
    for (i, ch) in value.chars().enumerate() {
        let escape = match context {
            "'" => {
                if ch == '\'' {
                    out.push_str("'\\''");
                    continue;
                }
                false
            }
            "\"" => "\"\\$`".contains(ch),
            _ => {
                ch.is_whitespace()
                    || "\\'\"$`!&;|()<>*?[]{}".contains(ch)
                    || (ch == '#' && (i == 0 || extglob))
                    || (ch == '=' && i == 0)
                    || (ch == '^' && extglob)
                    || (ch == '~' && (extglob || (i == 0 && literal_tilde)))
            }
        };
        if escape {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub(super) fn render(response: &Response, literal_tilde: bool) -> String {
    let context = env::var("_VP_COMP_QUOTE").unwrap_or_default();
    let extglob = env::var("_VP_EXTGLOB").is_ok_and(|s| s == "on");
    let mut output = String::new();
    for candidate in &response.candidates {
        let value = &candidate.value;
        match candidate.kind {
            CandidateKind::Command | CandidateKind::Option => {
                output.push_str("describe\t");
                output.push_str(&value.replace('\\', "\\\\").replace(':', "\\:"));
                if let Some(help) = &candidate.description {
                    output.push(':');
                    output.push_str(&help.replace('\\', "\\\\"));
                }
            }
            CandidateKind::Directory => {
                output.push_str("dir\t");
                output.push_str(&quote(
                    value.trim_end_matches('/'),
                    &context,
                    extglob,
                    literal_tilde,
                ));
            }
            _ => {
                output.push_str(if response.keep_order { "task\t" } else { "value\t" });
                output.push_str(&quote(value, &context, extglob, literal_tilde));
            }
        }
        output.push('\n');
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escapes_extended_globs_only_when_active() {
        assert_eq!(quote("web#test:unit", "", false, false), "web#test:unit");
        assert_eq!(quote("web#test:unit", "", true, false), r"web\#test:unit");
        assert_eq!(quote("#leading", "", false, false), r"\#leading");
        assert_eq!(quote("~/literal", "", false, true), r"\~/literal");
        assert_eq!(quote("~/home", "", false, false), "~/home");
        assert_eq!(quote("web#test:unit", "'", true, false), "web#test:unit");
    }
}
