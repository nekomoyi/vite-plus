#![warn(clippy::print_stdout, clippy::print_stderr)]

use std::env;
use vt_path::AbsolutePathBuf;

use super::{Request, bash_lexer, engine, path};

pub(super) fn complete(cwd: AbsolutePathBuf) -> Option<String> {
    let line = env::var("_VP_COMP_LINE").ok()?;
    let point = env::var("_VP_COMP_POINT").ok().and_then(|s| s.parse().ok()).unwrap_or(line.len());
    let bash_major = env::var("_VP_BASH_V").ok().and_then(|s| s.parse().ok()).unwrap_or(4);
    let breaks = env::var("_VP_COMP_WORDBREAKS").unwrap_or_else(|_| "=:".into());
    let before = bash_lexer::before_cursor(&line, point, bash_major);
    let mid_line = before.len() < line.len();
    let line = bash_lexer::parse(before, &breaks)?;
    let index = line.words.len() - 1;
    let request = Request::new(line.words, index, cwd)?;
    let mut response = engine::complete(&request);
    path::enumerate(&mut response, request.current(), line.literal_tilde);
    if response.candidates.is_empty() {
        return None;
    }
    // Readline closes an open quote itself, even in nospace mode.
    let mut output = match (response.no_space || mid_line, line.quote) {
        (true, _) => "nospace\n",
        (false, Some(_)) => "quoted\n",
        (false, None) => "space\n",
    }
    .to_owned();
    let trim = request.current().get(..line.trim)?;
    for item in response.candidates {
        let value = item.value.strip_prefix(trim).unwrap_or(&item.value);
        for (i, ch) in value.chars().enumerate() {
            match line.quote {
                Some('\'') if ch == '\'' => {
                    output.push_str("'\\''");
                    continue;
                }
                Some('"') if "\"\\$`".contains(ch) => output.push('\\'),
                None if ch.is_whitespace()
                    || "\\'\"$`!&;|()<>*?[]{}".contains(ch)
                    || (i == 0 && (ch == '#' || (line.literal_tilde && ch == '~'))) =>
                {
                    output.push('\\')
                }
                _ => {}
            }
            output.push(ch);
        }
        output.push('\n');
    }
    Some(output)
}
