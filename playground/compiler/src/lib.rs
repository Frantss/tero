use tero::diagnostic::Diagnostic;
use wasm_bindgen::prelude::wasm_bindgen;

const FILE_NAME: &str = "playground.tero";

#[wasm_bindgen(getter_with_clone)]
pub struct Compilation {
    pub javascript: Option<String>,
    pub problems: Vec<Problem>,
}

#[wasm_bindgen(getter_with_clone)]
#[derive(Clone)]
pub struct Problem {
    pub message: String,
    pub text: String,
    pub from: usize,
    pub to: usize,
}

#[wasm_bindgen]
pub fn compile(source: &str) -> Compilation {
    match tero::compile_to_js(source, FILE_NAME) {
        Ok(javascript) => Compilation {
            javascript: Some(javascript),
            problems: Vec::new(),
        },
        Err(diagnostics) => Compilation {
            javascript: None,
            problems: diagnostics
                .iter()
                .map(|diagnostic| problem(diagnostic, source))
                .collect(),
        },
    }
}

fn problem(diagnostic: &Diagnostic, source: &str) -> Problem {
    Problem {
        message: diagnostic.message.clone(),
        text: diagnostic.render(FILE_NAME, source),
        from: utf16_offset(source, diagnostic.span.start),
        to: utf16_offset(source, diagnostic.span.end),
    }
}

fn utf16_offset(source: &str, byte_offset: usize) -> usize {
    source
        .get(..byte_offset)
        .unwrap_or(source)
        .encode_utf16()
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_a_valid_program_to_javascript() {
        let source = "from \"host/terminal\" import { terminal }\n\nfn main() -> Unit {\n  provide terminal()\n  Console.print(\"hi\")\n}\n";
        let compilation = compile(source);
        assert!(compilation.problems.is_empty());
        assert!(compilation.javascript.is_some());
    }

    #[test]
    fn reports_problems_with_utf16_offsets() {
        let source = "fn main() -> Unit {\n  let summer = \"\u{e9}t\u{e9} \u{1f600}\"\n  oops\n}\n";
        let compilation = compile(source);
        let unknown = compilation
            .problems
            .iter()
            .find(|problem| problem.message.contains("oops"))
            .expect("the unknown name is reported");
        let utf16: Vec<u16> = source.encode_utf16().collect();
        assert!(compilation.javascript.is_none());
        assert_eq!(
            String::from_utf16_lossy(&utf16[unknown.from..unknown.to]),
            "oops"
        );
    }
}
