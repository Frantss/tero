use crate::source::SourceMap;
use crate::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Option<Span>,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span: Some(span),
        }
    }

    pub fn without_location(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: None,
        }
    }

    pub fn render(&self, sources: &SourceMap) -> String {
        match self.span {
            None => format!("error: {}", self.message),
            Some(span) => {
                let file = sources.file(span.file);
                let (line, column) = line_and_column(&file.text, span.start);
                format!("{}:{line}:{column}: error: {}", file.path, self.message)
            }
        }
    }
}

pub fn render_all(diagnostics: &[Diagnostic], sources: &SourceMap) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(sources))
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_path_line_and_column() {
        let mut sources = SourceMap::default();
        let file = sources.add("main.tero", "fn main() -> Unit {\n  oops;\n}");
        let diagnostic = Diagnostic::new("unknown name `oops`", Span::new(file, 22, 26));
        assert_eq!(
            diagnostic.render(&sources),
            "main.tero:2:3: error: unknown name `oops`"
        );
    }

    #[test]
    fn renders_diagnostics_without_location() {
        let sources = SourceMap::default();
        let diagnostic = Diagnostic::without_location("cannot find project.tero");
        assert_eq!(
            diagnostic.render(&sources),
            "error: cannot find project.tero"
        );
    }
}
