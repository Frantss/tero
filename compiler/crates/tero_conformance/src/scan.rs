#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Code,
    Comment,
    Text,
}

struct Scanner<'a> {
    bytes: &'a [u8],
    position: usize,
    depth: i32,
}

impl<'a> Scanner<'a> {
    fn new(text: &'a str) -> Scanner<'a> {
        Scanner {
            bytes: text.as_bytes(),
            position: 0,
            depth: 0,
        }
    }

    fn skip_comment(&mut self) {
        while self.position < self.bytes.len() && self.bytes[self.position] != b'\n' {
            self.position += 1;
        }
    }

    fn skip_text(&mut self, closing: u8) {
        self.position += 1;
        while self.position < self.bytes.len() {
            let byte = self.bytes[self.position];
            self.position += 1;
            if byte == b'\\' && closing == b'"' {
                self.position += 1;
            } else if byte == closing {
                return;
            }
        }
    }
}

pub fn region_at(text: &str, offset: usize) -> Region {
    let mut scanner = Scanner::new(text);
    while scanner.position < offset.min(scanner.bytes.len()) {
        let start = scanner.position;
        match scanner.bytes[start] {
            b'/' if scanner.bytes.get(start + 1) == Some(&b'/') => {
                scanner.skip_comment();
                if scanner.position > offset {
                    return Region::Comment;
                }
            }
            quote @ (b'"' | b'`') => {
                scanner.skip_text(quote);
                if scanner.position > offset {
                    return Region::Text;
                }
            }
            _ => scanner.position += 1,
        }
    }
    Region::Code
}

pub fn top_level_heads(text: &str) -> Vec<&str> {
    let mut scanner = Scanner::new(text);
    let mut heads = Vec::new();
    let mut line_start = true;
    while scanner.position < scanner.bytes.len() {
        let start = scanner.position;
        let byte = scanner.bytes[start];
        if line_start && scanner.depth == 0 && byte != b' ' && byte != b'\n' && byte != b'/' {
            let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
            heads.push(&text[start..end]);
        }
        line_start = false;
        match byte {
            b'\n' => {
                line_start = true;
                scanner.position += 1;
            }
            b'/' if scanner.bytes.get(start + 1) == Some(&b'/') => scanner.skip_comment(),
            quote @ (b'"' | b'`') => {
                scanner.skip_text(quote);
                line_start = false;
            }
            b'{' | b'(' | b'[' => {
                scanner.depth += 1;
                scanner.position += 1;
            }
            b'}' | b')' | b']' => {
                scanner.depth -= 1;
                scanner.position += 1;
            }
            _ => scanner.position += 1,
        }
    }
    heads
}

pub fn declares_main(text: &str) -> bool {
    let mut scanner = Scanner::new(text);
    let mut previous = String::new();
    let mut current = String::new();
    let mut found = false;
    let flush = |previous: &mut String, current: &mut String, next: Option<u8>, depth: i32| {
        if current.is_empty() {
            return false;
        }
        let hit = depth == 0 && previous == "fn" && current == "main" && next == Some(b'(');
        *previous = std::mem::take(current);
        hit
    };
    while scanner.position < scanner.bytes.len() {
        let start = scanner.position;
        let byte = scanner.bytes[start];
        if byte.is_ascii_alphanumeric() || byte == b'_' {
            current.push(byte as char);
            scanner.position += 1;
            continue;
        }
        let next = scanner.bytes[start..]
            .iter()
            .copied()
            .find(|byte| !byte.is_ascii_whitespace());
        found |= flush(&mut previous, &mut current, next, scanner.depth);
        match byte {
            b'/' if scanner.bytes.get(start + 1) == Some(&b'/') => scanner.skip_comment(),
            quote @ (b'"' | b'`') => {
                scanner.skip_text(quote);
                previous.clear();
            }
            b'{' | b'(' | b'[' => {
                scanner.depth += 1;
                scanner.position += 1;
                previous.clear();
            }
            b'}' | b')' | b']' => {
                scanner.depth -= 1;
                scanner.position += 1;
                previous.clear();
            }
            byte if byte.is_ascii_whitespace() => scanner.position += 1,
            _ => {
                scanner.position += 1;
                previous.clear();
            }
        }
    }
    found
}
