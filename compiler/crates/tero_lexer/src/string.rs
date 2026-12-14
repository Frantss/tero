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
        Rejection::undecided(
            lexical::interpolation::SPACING,
            open,
            end,
            format!("the interpolation `{{{content}}}`, which has whitespace inside its braces,"),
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

fn stray_close_brace(at: usize) -> Rejection {
    Rejection::undecided(
        lexical::string::CLOSE_BRACE,
        at,
        at + 1,
        "a `}` that closes no interpolation",
    )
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
                                        "`\\{escaped}` is not an escape: the escapes are `\\n`, `\\t`, `\\\"`, `\\\\` and `\\{{`"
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
                note(&mut first_error, stray_close_brace(cursor));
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
    Interpolation {
        path: Vec<PathSegment>,
        start: usize,
        end: usize,
    },
}

type Line = Vec<Piece>;

fn is_indent_char(character: char) -> bool {
    character == ' ' || character == '\t'
}

fn indentation(line: &Line) -> &str {
    match line.first() {
        Some(Piece::Text(text)) => {
            &text[..text.len() - text.trim_start_matches(is_indent_char).len()]
        }
        _ => "",
    }
}

fn is_blank(line: &Line) -> bool {
    line.iter().all(|piece| match piece {
        Piece::Text(text) => text.chars().all(is_indent_char),
        Piece::Interpolation { .. } => false,
    })
}

fn split_lines(pieces: Vec<Piece>) -> Vec<Line> {
    let mut lines: Vec<Line> = vec![Vec::new()];
    for piece in pieces {
        match piece {
            Piece::Text(text) => {
                let mut segments = text.split('\n');
                let first = segments.next().unwrap_or("");
                if !first.is_empty() {
                    lines
                        .last_mut()
                        .unwrap()
                        .push(Piece::Text(first.to_string()));
                }
                for segment in segments {
                    lines.push(Vec::new());
                    if !segment.is_empty() {
                        lines
                            .last_mut()
                            .unwrap()
                            .push(Piece::Text(segment.to_string()));
                    }
                }
            }
            interpolation => lines.last_mut().unwrap().push(interpolation),
        }
    }
    lines
}

fn dedent(pieces: Vec<Piece>, start: usize, end: usize) -> Result<StringLiteral, Rejection> {
    let mut lines = split_lines(pieces);
    lines.remove(0);
    if lines.last().is_some_and(is_blank) {
        lines.pop();
    }
    let content_lines: Vec<&Line> = lines.iter().filter(|line| !is_blank(line)).collect();
    let mut indent_chars = content_lines
        .iter()
        .flat_map(|line| indentation(line).chars());
    let mixed = match indent_chars.next() {
        Some(first) => indent_chars.any(|character| character != first),
        None => false,
    };
    if mixed {
        return Err(Rejection::undecided(
            lexical::multi_line::MIXED_INDENT,
            start,
            end,
            "a backtick string whose indentation mixes tabs and spaces",
        ));
    }
    let common = content_lines
        .iter()
        .map(|line| indentation(line).len())
        .min()
        .unwrap_or(0);
    let counting_blank_lines = lines
        .iter()
        .map(|line| match line.first() {
            Some(Piece::Text(text)) if is_blank(line) => text.len(),
            _ => indentation(line).len(),
        })
        .min()
        .unwrap_or(0);
    if !content_lines.is_empty() && counting_blank_lines != common {
        return Err(Rejection::undecided(
            lexical::multi_line::BLANK_LINES,
            start,
            end,
            "a backtick string with a blank line indented less than the text",
        ));
    }
    let mut parts = Parts::default();
    for (index, line) in lines.into_iter().enumerate() {
        if index > 0 {
            parts.push_char('\n');
        }
        for (position, piece) in line.into_iter().enumerate() {
            match piece {
                Piece::Text(text) if position == 0 => {
                    parts.push_str(&text[common.min(text.len())..])
                }
                Piece::Text(text) => parts.push_str(&text),
                Piece::Interpolation { path, start, end } => {
                    parts.push_interpolation(path, start, end)
                }
            }
        }
    }
    Ok(parts.finish(true))
}

pub(crate) fn scan_multi_line(text: &str, start: usize) -> Scanned {
    let mut cursor = start + 1;
    let opening_break = text.as_bytes().get(cursor) == Some(&b'\n');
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
                note(
                    &mut first_error,
                    Rejection::undecided(
                        lexical::multi_line::ESCAPES,
                        cursor,
                        cursor + 1,
                        "a backslash in a backtick string",
                    ),
                );
                current.push('\\');
                cursor += 1;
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
                note(&mut first_error, stray_close_brace(cursor));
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
