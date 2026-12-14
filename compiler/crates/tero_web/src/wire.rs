use std::fmt::Write;

use tero_base::{Code, Diagnostic, SourceMap, Span, VirtualProject};
use tero_wasm::push_string;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum OutputKind {
    Module = 0,
    Diagnostics = 1,
    BadInput = 2,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    Truncated,
    NotUtf8,
}

pub fn encode_project(project: &VirtualProject) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(project.files.len() as u32).to_le_bytes());
    for (path, text) in &project.files {
        for part in [path.as_bytes(), text.as_bytes()] {
            bytes.extend_from_slice(&(part.len() as u32).to_le_bytes());
            bytes.extend_from_slice(part);
        }
    }
    bytes
}

pub fn decode_project(bytes: &[u8]) -> Result<VirtualProject, WireError> {
    let mut reader = Reader { bytes, position: 0 };
    let count = reader.u32()?;
    let mut project = VirtualProject::new();
    for _ in 0..count {
        let path = reader.text()?;
        let text = reader.text()?;
        project.insert(path, text);
    }
    if reader.position != bytes.len() {
        return Err(WireError::Truncated);
    }
    Ok(project)
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], WireError> {
        let end = self.position.checked_add(len).ok_or(WireError::Truncated)?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or(WireError::Truncated)?;
        self.position = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, WireError> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn text(&mut self) -> Result<&'a str, WireError> {
        let len = self.u32()? as usize;
        std::str::from_utf8(self.take(len)?).map_err(|_| WireError::NotUtf8)
    }
}

pub fn diagnostics_json(
    sources: &SourceMap,
    diagnostics: &[Diagnostic],
    backend: Option<(Option<Span>, &str, &str)>,
) -> String {
    let mut json = String::from("[");
    for diagnostic in diagnostics {
        if json.len() > 1 {
            json.push(',');
        }
        let (kind, rule) = match diagnostic.code {
            Code::Rule(rule) => ("rule", Some(rule.as_str())),
            Code::Undecided(rule) => ("undecided", Some(rule.as_str())),
            Code::Unsupported(rule) => ("unsupported", Some(rule.as_str())),
            Code::NotImplemented(_) => ("not_implemented", None),
        };
        json.push_str("{\"kind\":");
        push_string(&mut json, kind);
        json.push_str(",\"rule\":");
        match rule {
            Some(rule) => push_string(&mut json, rule),
            None => json.push_str("null"),
        }
        push_place(&mut json, sources, Some(diagnostic.span));
        json.push_str(",\"message\":");
        push_string(&mut json, &diagnostic.message);
        json.push_str(",\"labels\":[");
        for (index, label) in diagnostic.labels.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push('{');
            push_place(&mut json, sources, Some(label.span));
            json.push_str(",\"message\":");
            push_string(&mut json, &label.message);
            json.push('}');
        }
        json.push_str("]}");
    }
    if let Some((span, message, kind)) = backend {
        if json.len() > 1 {
            json.push(',');
        }
        json.push_str("{\"kind\":");
        push_string(&mut json, kind);
        json.push_str(",\"rule\":null");
        push_place(&mut json, sources, span);
        json.push_str(",\"message\":");
        push_string(&mut json, message);
        json.push_str(",\"labels\":[]}");
    }
    json.push(']');
    json.replace("[{,", "[{")
}

fn push_place(json: &mut String, sources: &SourceMap, span: Option<Span>) {
    if json.ends_with('{') {
        json.push_str("\"path\":");
    } else {
        json.push_str(",\"path\":");
    }
    let Some(span) = span.filter(|span| (span.file.0 as usize) < sources.files().len()) else {
        json.push_str("null,\"start\":null,\"end\":null");
        return;
    };
    let file = sources.get(span.file);
    push_string(json, &file.path);
    for (name, offset) in [("start", span.start), ("end", span.end)] {
        let offset = offset.min(file.text.len() as u32);
        let (line, column) = file.line_col(offset);
        let _ = write!(
            json,
            ",\"{name}\":{{\"line\":{line},\"column\":{column},\"offset\":{offset}}}"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_round_trip_through_the_wire() {
        let project = VirtualProject::new()
            .with_file("project.tero", "fn project() {}")
            .with_file("app/main.tero", "fn main() -> ExitCode {}");
        let decoded = decode_project(&encode_project(&project)).expect("a project");
        assert_eq!(decoded, project);
    }

    #[test]
    fn truncated_input_is_an_error() {
        let bytes = encode_project(&VirtualProject::new().with_file("a.tero", "x"));
        assert_eq!(
            decode_project(&bytes[..bytes.len() - 1]),
            Err(WireError::Truncated)
        );
    }
}
