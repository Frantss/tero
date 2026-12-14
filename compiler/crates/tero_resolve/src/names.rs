use tero_base::FileKind;

use crate::MachineOp;

pub(crate) fn is_snake(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
}

pub(crate) fn is_pascal(text: &str) -> bool {
    text.chars()
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
}

const KEYWORDS: [&str; 28] = [
    "and", "as", "brand", "catch", "cleanup", "effect", "else", "fail", "fails", "false", "fn",
    "for", "from", "handler", "import", "let", "machine", "match", "needs", "not", "opaque", "or",
    "return", "true", "try", "type", "when", "with",
];

const TEST_WORDS: [&str; 5] = ["test", "integration", "suite", "check", "any"];

const BUILD_WORDS: [&str; 2] = ["project", "module"];

pub(crate) fn is_keyword(text: &str, kind: FileKind) -> bool {
    KEYWORDS.contains(&text)
        || (kind == FileKind::Test && TEST_WORDS.contains(&text))
        || (matches!(kind, FileKind::Project | FileKind::Module) && BUILD_WORDS.contains(&text))
}

pub(crate) fn machine_operation(text: &str) -> Option<MachineOp> {
    match text {
        "start" => Some(MachineOp::Start),
        "send" => Some(MachineOp::Send),
        "wait" => Some(MachineOp::Wait),
        "snapshot" => Some(MachineOp::Snapshot),
        "done" => Some(MachineOp::Done),
        "run" => Some(MachineOp::Run),
        _ => None,
    }
}
