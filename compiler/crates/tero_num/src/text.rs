use core::fmt::{self, Write};

mod float;

pub use float::{
    FLOAT_TEXT_CAPACITY, ShortestDigits, UndecidedFloatText, float_literal_text, float_text,
    shortest_digits,
};

pub const INT_TEXT_CAPACITY: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed<const N: usize> {
    bytes: [u8; N],
    length: usize,
}

impl<const N: usize> Fixed<N> {
    pub fn new() -> Fixed<N> {
        Fixed {
            bytes: [0; N],
            length: 0,
        }
    }

    pub fn push(&mut self, byte: u8) {
        if self.length < N {
            self.bytes[self.length] = byte;
            self.length += 1;
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).unwrap_or("")
    }
}

impl<const N: usize> Default for Fixed<N> {
    fn default() -> Fixed<N> {
        Fixed::new()
    }
}

impl<const N: usize> Write for Fixed<N> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if self.length + text.len() > N {
            return Err(fmt::Error);
        }
        self.bytes[self.length..self.length + text.len()].copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}

pub fn int_text(value: i64) -> Fixed<INT_TEXT_CAPACITY> {
    let mut digits = [0u8; INT_TEXT_CAPACITY];
    let mut count = 0;
    let mut rest = value.unsigned_abs();
    loop {
        digits[count] = b'0' + (rest % 10) as u8;
        count += 1;
        rest /= 10;
        if rest == 0 {
            break;
        }
    }
    let mut out = Fixed::new();
    if value < 0 {
        out.push(b'-');
    }
    for index in (0..count).rev() {
        out.push(digits[index]);
    }
    out
}

pub fn bool_text(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}
