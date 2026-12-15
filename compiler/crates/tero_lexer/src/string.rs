use tero_base::{PathSegment, StringLiteral, StringPart};
use tero_rules::lexical;

use crate::scan::{Rejection, Scanned, is_snake_name, note};
use crate::token::TokenKind;

#[derive(Default)]
struct Parts {
    parts: Vec<StringPart>,
    text: String,
}

impl Parts {
    fn push_char(&mut self, character: char) {
        self.text.push(character);
    }

    fn push_str(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn flush(&mut self) {
        if !self.text.is_empty() {
            self.parts
                .push(StringPart::Text(std::mem::take(&mut self.text)));
        }
    }

    fn push_interpolation(&mut self, path: Vec<PathSegment>, start: usize, end: usize) {
        self.flush();
        self.parts.push(StringPart::Interpolation {
            path,
            start: start as u32,
            end: end as u32,
        });
    }

    fn finish(mut self, multi_line: bool) -> StringLiteral {
        self.flush();
        StringLiteral {
            parts: self.parts,
            multi_line,
        }
    }
}

enum Interpolated {
    Path { path: Vec<PathSegment>, end: usize },
    Rejected { rejection: Rejection, resume: usize },
}

fn field_path(content: &str, content_start: usize) -> Option<Vec<PathSegment>> {
    let mut segments = Vec::new();
    let mut offset = content_start;
    for segment in content.split('.') {
        if !is_snake_name(segment) {
            return None;
        }
        segments.push(PathSegment {
            text: segment.to_string(),
            start: offset as u32,
            end: (offset + segment.len()) as u32,
        });
        offset += segment.len() + 1;
    }
    Some(segments)
}

#[cfg(test)]
thread_local! {
    pub(crate) static BRACE_SEARCH_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn find_closing_brace(text: &str, body: usize, terminator: char) -> Result<usize, usize> {
    for (offset, character) in text[body..].char_indices() {
        #[cfg(test)]
        BRACE_SEARCH_STEPS.with(|steps| steps.set(steps.get() + 1));
        if character == '}' {
            return Ok(body + offset);
        }
        if character == terminator || character == '\n' {
            return Err(body + offset);
        }
    }
    Err(text.len())
}

fn scan_interpolation(
    text: &str,
    open: usize,
    terminator: char,
    unclosed_until: &mut usize,
) -> Interpolated {
    let body = open + 1;
    let close = if open < *unclosed_until {
        None
    } else {
        match find_closing_brace(text, body, terminator) {
            Ok(close) => Some(close),
            Err(stopped_at) => {
                *unclosed_until = stopped_at;
                None
            }
        }
    };
    let Some(close) = close else {
        return Interpolated::Rejected {
            rejection: Rejection::broken(
                lexical::string::BRACE,
                open,
                open + 1,
                "this `{` starts an interpolation that has no closing `}`: write `\\{` for a literal brace",
            ),
            resume: open + 1,
        };
    };
    let end = close + 1;
    let content = &text[body..close];
    if let Some(path) = field_path(content, body) {
        return Interpolated::Path { path, end };
    }
    let trimmed = content.trim_matches([' ', '\t']);
    let rejection = if trimmed != content && field_path(trimmed, body).is_some() {
        Rejection::broken(
            lexical::interpolation::SPACING,
            open,
            end,
            format!(
                "the interpolation `{{{content}}}` has whitespace inside its braces: write `{{{trimmed}}}`"
            ),
        )
    } else {
        Rejection::broken(
            lexical::interpolation::FORM,
            open,
            end,
            format!("the interpolation `{{{content}}}` holds more than a name or a field path"),
        )
    };
    Interpolated::Rejected {
        rejection,
        resume: end,
    }
}

/// `\u{hex}` at `cursor`, which holds the backslash: the character and the bytes the escape takes, or the bytes of what was read and the reason it isn't an escape. `None` when no `{` follows the `u`.
fn unicode_escape(text: &str, cursor: usize) -> Option<Result<(char, usize), (usize, String)>> {
    let rest = text[cursor..].strip_prefix("\\u{")?;
    let digits = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
    let consumed = 3 + digits;
    let closed = rest.as_bytes().get(digits) == Some(&b'}');
    if !closed || digits == 0 || digits > 6 {
        return Some(Err((
            consumed,
            "a `\\u{` escape holds one to six hexadecimal digits and then `}`".to_string(),
        )));
    }
    let value = u32::from_str_radix(&rest[..digits], 16).unwrap_or(u32::MAX);
    match char::from_u32(value) {
        Some(character) => Some(Ok((character, consumed + 1))),
        None => Some(Err((
            consumed + 1,
            format!(
                "`\\u{{{}}}` is not a Unicode scalar value: it is above 10FFFF or in D800 to DFFF",
                &rest[..digits]
            ),
        ))),
    }
}

pub(crate) fn scan_string(text: &str, start: usize) -> Scanned {
    let mut cursor = start + 1;
    let mut parts = Parts::default();
    let mut first_error: Option<Rejection> = None;
    let mut unclosed_until = 0;
    loop {
        let Some(character) = text[cursor..].chars().next() else {
            note(
                &mut first_error,
                Rejection::broken(
                    lexical::string::QUOTES,
                    start,
                    start + 1,
                    "this string has no closing double quote",
                ),
            );
            break;
        };
        match character {
            '\n' => {
                note(
                    &mut first_error,
                    Rejection::broken(
                        lexical::string::ONE_LINE,
                        start,
                        cursor,
                        "a double-quoted string can't span lines: use a backtick string for text on several lines",
                    ),
                );
                cursor += 1;
            }
            '"' => {
                cursor += 1;
                break;
            }
            '\\' => {
                let escaped = text[cursor + 1..].chars().next();
                if let Some(unicode) = unicode_escape(text, cursor) {
                    match unicode {
                        Ok((character, length)) => {
                            parts.push_char(character);
                            cursor += length;
                        }
                        Err((length, message)) => {
                            note(
                                &mut first_error,
                                Rejection::broken(
                                    lexical::string::UNICODE_ESCAPE,
                                    cursor,
                                    cursor + length,
                                    message,
                                ),
                            );
                            cursor += length;
                        }
                    }
                    continue;
                }
                match escaped {
                    Some('n') => parts.push_char('\n'),
                    Some('t') => parts.push_char('\t'),
                    Some('"') => parts.push_char('"'),
                    Some('\\') => parts.push_char('\\'),
                    Some('{') => parts.push_char('{'),
                    _ => {
                        let length = escaped
                            .filter(|escaped| *escaped != '\n')
                            .map_or(0, char::len_utf8);
                        note(
                            &mut first_error,
                            Rejection::broken(
                                lexical::string::ESCAPE_CLOSED,
                                cursor,
                                cursor + 1 + length,
                                match escaped {
                                    Some(escaped) if length > 0 => format!(
                                        "`\\{escaped}` is not an escape: the escapes are `\\n`, `\\t`, `\\\"`, `\\\\`, `\\{{` and `\\u{{...}}`"
                                    ),
                                    _ => "a backslash at the end of the line starts no escape"
                                        .to_string(),
                                },
                            ),
                        );
                        cursor += 1 + length;
                        continue;
                    }
                }
                cursor += 1 + escaped.map_or(0, char::len_utf8);
            }
            '{' => match scan_interpolation(text, cursor, '"', &mut unclosed_until) {
                Interpolated::Path { path, end } => {
                    parts.push_interpolation(path, cursor, end);
                    cursor = end;
                }
                Interpolated::Rejected { rejection, resume } => {
                    note(&mut first_error, rejection);
                    cursor = resume;
                }
            },
            '}' => {
                parts.push_char('}');
                cursor += 1;
            }
            other => {
                parts.push_char(other);
                cursor += other.len_utf8();
            }
        }
    }
    Scanned {
        end: cursor,
        outcome: match first_error {
            Some(rejection) => Err(rejection),
            None => Ok(TokenKind::String(parts.finish(false))),
        },
    }
}

enum Piece {
    Text(String),
    Escaped(char),
    Interpolation {
        path: Vec<PathSegment>,
        start: usize,
        end: usize,
    },
}

/// One source line of a backtick string. `cr` says that a carriage return stood right before the
/// line feed that ends the line: it belongs to the line break, not to the text.
struct Line {
    pieces: Vec<Piece>,
    cr: bool,
}

#[cfg(test)]
thread_local! {
    pub(crate) static DEDENT_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn is_indent_char(character: char) -> bool {
    character == ' ' || character == '\t'
}

fn indentation(line: &Line) -> &str {
    match line.pieces.first() {
        Some(Piece::Text(text)) => {
            &text[..text.len() - text.trim_start_matches(is_indent_char).len()]
        }
        _ => "",
    }
}

fn is_blank(line: &Line) -> bool {
    line.pieces.iter().all(|piece| match piece {
        Piece::Text(text) => text.chars().all(is_indent_char),
        Piece::Escaped(_) | Piece::Interpolation { .. } => false,
    })
}

fn split_lines(pieces: Vec<Piece>) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Line {
        pieces: Vec::new(),
        cr: false,
    }];
    for piece in pieces {
        match piece {
            Piece::Text(text) => {
                let mut segments = text.split('\n');
                let first = segments.next().unwrap_or("");
                if !first.is_empty() {
                    lines
                        .last_mut()
                        .unwrap()
                        .pieces
                        .push(Piece::Text(first.to_string()));
                }
                for segment in segments {
                    let ended = lines.last_mut().unwrap();
                    if let Some(Piece::Text(last)) = ended.pieces.last_mut()
                        && last.ends_with('\r')
                    {
                        last.pop();
                        ended.cr = true;
                        if last.is_empty() {
                            ended.pieces.pop();
                        }
                    }
                    lines.push(Line {
                        pieces: Vec::new(),
                        cr: false,
                    });
                    if !segment.is_empty() {
                        lines
                            .last_mut()
                            .unwrap()
                            .pieces
                            .push(Piece::Text(segment.to_string()));
                    }
                }
            }
            other => lines.last_mut().unwrap().pieces.push(other),
        }
    }
    lines
}

fn dedent(pieces: Vec<Piece>, start: usize, end: usize) -> Result<StringLiteral, Rejection> {
    let mut lines = split_lines(pieces);
    lines.remove(0);
    if lines.last().is_some_and(is_blank) {
        lines.pop();
        if let Some(previous) = lines.last_mut() {
            previous.cr = false;
        }
    }
    // The lines that hold text decide the indentation; a blank line takes no part in it.
    let mut longest = "";
    let mut shortest = usize::MAX;
    for line in &lines {
        #[cfg(test)]
        DEDENT_STEPS.with(|steps| steps.set(steps.get() + 1));
        if is_blank(line) {
            continue;
        }
        let indent = indentation(line);
        shortest = shortest.min(indent.len());
        if indent.len() > longest.len() {
            longest = indent;
        }
    }
    for line in &lines {
        #[cfg(test)]
        DEDENT_STEPS.with(|steps| steps.set(steps.get() + 1));
        if !is_blank(line) && !longest.starts_with(indentation(line)) {
            return Err(Rejection::broken(
                lexical::multi_line::MIXED_INDENT,
                start,
                end,
                "the lines of this backtick string are indented with tabs where others have spaces: a line's indentation must be the start of the longest indentation",
            ));
        }
    }
    let common = if shortest == usize::MAX { 0 } else { shortest };
    let mut parts = Parts::default();
    for (index, line) in lines.into_iter().enumerate() {
        #[cfg(test)]
        DEDENT_STEPS.with(|steps| steps.set(steps.get() + 1));
        if index > 0 {
            parts.push_char('\n');
        }
        let blank = is_blank(&line);
        if line.cr {
            // The carriage return of a line break stays in the value as it stood in the source.
            if !blank {
                emit_line(&mut parts, line.pieces, common);
            }
            parts.push_char('\r');
            continue;
        }
        if !blank {
            emit_line(&mut parts, line.pieces, common);
        }
    }
    Ok(parts.finish(true))
}

fn emit_line(parts: &mut Parts, pieces: Vec<Piece>, common: usize) {
    for (position, piece) in pieces.into_iter().enumerate() {
        match piece {
            Piece::Text(text) if position == 0 => parts.push_str(&text[common.min(text.len())..]),
            Piece::Text(text) => parts.push_str(&text),
            Piece::Escaped(character) => parts.push_char(character),
            Piece::Interpolation { path, start, end } => parts.push_interpolation(path, start, end),
        }
    }
}

pub(crate) fn scan_multi_line(text: &str, start: usize) -> Scanned {
    let mut cursor = start + 1;
    let opening_break = text[cursor..].starts_with('\n') || text[cursor..].starts_with("\r\n");
    let mut pieces: Vec<Piece> = Vec::new();
    let mut current = String::new();
    let mut saw_newline = false;
    let mut closed = false;
    let mut first_error: Option<Rejection> = None;
    let mut unclosed_until = 0;
    loop {
        let Some(character) = text[cursor..].chars().next() else {
            note(
                &mut first_error,
                Rejection::broken(
                    lexical::multi_line::BACKTICK,
                    start,
                    start + 1,
                    "this backtick string has no closing backtick",
                ),
            );
            break;
        };
        match character {
            '`' => {
                cursor += 1;
                closed = true;
                break;
            }
            '\n' => {
                saw_newline = true;
                current.push('\n');
                cursor += 1;
            }
            '\\' => {
                let escaped = text[cursor + 1..].chars().next();
                if let Some(unicode) = unicode_escape(text, cursor) {
                    match unicode {
                        Ok((character, length)) => {
                            if !current.is_empty() {
                                pieces.push(Piece::Text(std::mem::take(&mut current)));
                            }
                            pieces.push(Piece::Escaped(character));
                            cursor += length;
                        }
                        Err((length, message)) => {
                            note(
                                &mut first_error,
                                Rejection::broken(
                                    lexical::string::UNICODE_ESCAPE,
                                    cursor,
                                    cursor + length,
                                    message,
                                ),
                            );
                            cursor += length;
                        }
                    }
                    continue;
                }
                let value = match escaped {
                    Some('n') => Some('\n'),
                    Some('t') => Some('\t'),
                    Some('\\') => Some('\\'),
                    Some('{') => Some('{'),
                    Some('`') => Some('`'),
                    _ => None,
                };
                match value {
                    Some(value) => {
                        if !current.is_empty() {
                            pieces.push(Piece::Text(std::mem::take(&mut current)));
                        }
                        pieces.push(Piece::Escaped(value));
                        cursor += 2;
                    }
                    None => {
                        let length = escaped
                            .filter(|escaped| *escaped != '\n')
                            .map_or(0, char::len_utf8);
                        note(
                            &mut first_error,
                            Rejection::broken(
                                lexical::multi_line::ESCAPES,
                                cursor,
                                cursor + 1 + length,
                                match escaped {
                                    Some(escaped) if length > 0 => format!(
                                        "`\\{escaped}` is not an escape in a backtick string: the escapes are `\\n`, `\\t`, `\\\\`, `\\{{`, `\\`` and `\\u{{...}}`"
                                    ),
                                    _ => "a backslash at the end of the line starts no escape"
                                        .to_string(),
                                },
                            ),
                        );
                        cursor += 1 + length;
                    }
                }
            }
            '{' => match scan_interpolation(text, cursor, '`', &mut unclosed_until) {
                Interpolated::Path { path, end } => {
                    if !current.is_empty() {
                        pieces.push(Piece::Text(std::mem::take(&mut current)));
                    }
                    pieces.push(Piece::Interpolation {
                        path,
                        start: cursor,
                        end,
                    });
                    cursor = end;
                }
                Interpolated::Rejected { rejection, resume } => {
                    note(&mut first_error, rejection);
                    cursor = resume;
                }
            },
            '}' => {
                current.push('}');
                cursor += 1;
            }
            other => {
                current.push(other);
                cursor += other.len_utf8();
            }
        }
    }
    if closed && first_error.is_none() {
        if !saw_newline {
            note(
                &mut first_error,
                Rejection::broken(
                    lexical::multi_line::SPAN,
                    start,
                    cursor,
                    "a backtick string must span more than one line: write a one-line string between double quotes",
                ),
            );
        } else if !opening_break {
            note(
                &mut first_error,
                Rejection::broken(
                    lexical::multi_line::EDGES,
                    start,
                    start + 1,
                    "the text of a backtick string starts on the line after the opening backtick",
                ),
            );
        }
    }
    if !current.is_empty() {
        pieces.push(Piece::Text(current));
    }
    let outcome = match first_error {
        Some(rejection) => Err(rejection),
        None => dedent(pieces, start, cursor).map(TokenKind::String),
    };
    Scanned {
        end: cursor,
        outcome,
    }
}
