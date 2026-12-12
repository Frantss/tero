use crate::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }

    pub fn render(&self, file: &str, source: &str) -> String {
        let (line, column) = line_and_column(source, self.span.start);
        format!("{file}:{line}:{column}: error: {}", self.message)
    }
}

pub fn render_all(diagnostics: &[Diagnostic], file: &str, source: &str) -> String {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.render(file, source))
        .collect::<Vec<_>>()
        .join("\n")
}

fn line_and_column(source: &str, offset: usize) -> (usize, usize) {
    let before = source.get(..offset).unwrap_or(source);
    let line = before.matches('\n').count() + 1;
    let line_start = before.rfind('\n').map_or(0, |index| index + 1);
    let column = before[line_start..].chars().count() + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_file_line_and_column() {
        let source = "fn main() -> Unit {\n  oops\n}";
        let diagnostic = Diagnostic::new("unknown name `oops`", Span::new(22, 26));
        assert_eq!(
            diagnostic.render("main.tero", source),
            "main.tero:2:3: error: unknown name `oops`"
        );
    }
}
