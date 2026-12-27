#![warn(clippy::print_stdout, clippy::print_stderr)]

use super::Candidate;

pub(super) fn unquote(word: &str, single_quote_escapes: bool) -> String {
    let mut value = String::new();
    let mut quote = None;
    let mut chars = word.chars().peekable();
    while let Some(ch) = chars.next() {
        if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
        } else if ch == '\\' && quote == Some('\'') {
            if single_quote_escapes && let Some(next) = chars.next_if(|c| matches!(c, '\'' | '\\'))
            {
                value.push(next);
            } else {
                value.push(ch);
            }
        } else if ch == '\\' {
            if let Some(next) = chars.next() {
                value.push(next);
            }
        } else {
            value.push(ch);
        }
    }
    value
}

pub(super) fn render(items: &[Candidate]) -> String {
    let mut output = String::new();
    for item in items {
        output.push_str(&item.value);
        if let Some(help) = &item.description {
            output.push('\t');
            output.push_str(help.lines().next().unwrap_or_default());
        }
        output.push('\n');
    }
    output
}
