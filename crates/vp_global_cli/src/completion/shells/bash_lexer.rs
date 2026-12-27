#![warn(clippy::print_stdout, clippy::print_stderr)]

use super::super::path::expand_home;

#[derive(Default, Debug)]
pub(super) struct Line {
    pub words: Vec<String>,
    pub quote: Option<char>,
    pub trim: usize,
    pub literal_tilde: bool,
}

pub(super) fn before_cursor(line: &str, point: usize, bash_major: u32) -> &str {
    if bash_major < 4 {
        return &line[..line.floor_char_boundary(point)];
    }
    &line[..line.char_indices().nth(point).map_or(line.len(), |(i, _)| i)]
}

fn assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(key, _)| {
        !key.is_empty()
            && !key.starts_with(|ch: char| ch.is_ascii_digit())
            && key.chars().all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
    })
}

// Parse only literal words before the cursor. Never evaluate substitutions,
// redirects, or any other part of the command line as shell source.
pub(super) fn parse(line: &str, breaks: &str) -> Option<Line> {
    let mut result = Line::default();
    let mut word = String::new();
    let mut quote_start = 0;
    let mut started = false;
    let mut redirect = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if result.quote == Some(ch) {
            result.quote = None;
        } else if ch == '\\' && result.quote != Some('\'') {
            let next = chars.next()?;
            if result.quote == Some('"') && !"\"\\$`\n".contains(next) {
                word.push('\\');
            }
            if next != '\n' {
                if next == '~' && (matches!(word.as_str(), "" | "-C") || word.ends_with('=')) {
                    result.literal_tilde = true;
                }
                word.push(next);
                started = true;
            }
        } else if result.quote.is_some() {
            if ch == '~' && (matches!(word.as_str(), "" | "-C") || word.ends_with('=')) {
                result.literal_tilde = true;
            }
            word.push(ch);
        } else if matches!(ch, '\'' | '"') {
            started = true;
            quote_start = word.len();
            result.quote = Some(ch);
        } else if ch == '#' && !started {
            return None;
        } else if ch.is_whitespace() || ";&|()<>".contains(ch) {
            let redirection = matches!(ch, '<' | '>') || (ch == '&' && chars.peek() == Some(&'>'));
            let fd = redirection && word.bytes().all(|b| b.is_ascii_digit());
            if started && !fd {
                if redirect {
                    redirect = false;
                } else if !result.words.is_empty()
                    || (!assignment(&word) && !matches!(word.as_str(), "command" | "env"))
                {
                    if !result.literal_tilde && word.starts_with('~') {
                        word = expand_home(&word).to_string_lossy().into_owned();
                    }
                    result.words.push(std::mem::take(&mut word));
                }
            }
            word.clear();
            started = false;
            result.trim = 0;
            result.literal_tilde = false;
            if redirection {
                redirect = true;
                while chars.next_if(|c| matches!(c, '<' | '>' | '&' | '|')).is_some() {}
            } else if !ch.is_whitespace() || ch == '\n' {
                result.words.clear();
                redirect = false;
            }
        } else {
            started = true;
            word.push(ch);
            if breaks.contains(ch) {
                result.trim = word.len();
            }
        }
    }
    if redirect || result.words.is_empty() {
        return None;
    }
    // Only an unmatched opening quote moves Readline's replacement start.
    if result.quote.is_some() {
        result.trim = quote_start;
    }
    result.words.push(word);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_quotes_redirections_and_wordbreaks() {
        for head in [
            "echo ok && ",
            "false || ",
            "echo x; ",
            "cat x | ",
            "( ",
            "FOO=1 BAR='x y' ",
            "2>/tmp/out ",
        ] {
            let line = parse(&format!(r"{head}vpr -C team\ web 2>&1 web#check:t"), "=:").unwrap();
            assert_eq!(line.words, ["vpr", "-C", "team web", "web#check:t"]);
            assert_eq!(line.trim, 10);
        }
        assert_eq!(parse("vp run check:t", "=").unwrap().trim, 0);
        assert_eq!(parse("vpr web#check", "#").unwrap().trim, 4);
        assert_eq!(parse("command vpr -C web x", ":").unwrap().words, ["vpr", "-C", "web", "x"]);
        assert_eq!(parse("vpr -C=we", "=").unwrap().trim, 3);
        assert_eq!(parse("vp -C 'team web' run \"check:t", ":").unwrap().trim, 0);
        assert_eq!(parse(r"vp run check\:t", ":").unwrap().words[2], "check:t");
        assert_eq!(parse(r#"vp -C"apps/te"#, "=:").unwrap().trim, 2);
        assert_eq!(parse(r#"vp -C"apps/te""#, "=:").unwrap().trim, 0);
        assert_eq!(parse(r#"vpr "check:t"#, "=:").unwrap().trim, 0);
        assert!(parse("vpr -C='~/co'", "=:").unwrap().literal_tilde);
        assert!(parse(r"vpr -C=\~/co", "=:").unwrap().literal_tilde);
        assert!(parse("vp # comment", ":").is_none());
        assert!(parse("vp -C '~/app", ":").unwrap().literal_tilde);
        assert!(!parse("vp -C ~/app", ":").unwrap().literal_tilde);
    }

    #[test]
    fn unicode_cursor() {
        let line = "vp -C 中文 en after later";
        let prefix = "vp -C 中文 en";
        assert_eq!(before_cursor(line, prefix.len(), 3), prefix);
        assert_eq!(before_cursor(line, prefix.chars().count(), 4), prefix);
        assert_eq!(before_cursor(line, 7, 3), "vp -C ");
        assert_eq!(before_cursor(line, usize::MAX, 3), line);
    }
}
