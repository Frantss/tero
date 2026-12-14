pub const MAX_INT_TEXT_LEN: usize = 20;

pub struct IntText {
    buffer: [u8; MAX_INT_TEXT_LEN],
    start: usize,
}

impl IntText {
    pub fn new(value: i64) -> Self {
        let mut buffer = [0; MAX_INT_TEXT_LEN];
        let mut start = buffer.len();
        let mut rest = value.unsigned_abs();
        loop {
            start -= 1;
            buffer[start] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        if value < 0 {
            start -= 1;
            buffer[start] = b'-';
        }
        IntText { buffer, start }
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buffer[self.start..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: i64) -> String {
        String::from_utf8(IntText::new(value).as_bytes().to_vec()).expect("ascii")
    }

    #[test]
    fn zero_is_one_digit() {
        assert_eq!(text(0), "0");
    }

    #[test]
    fn small_values_have_no_padding_and_no_plus_sign() {
        assert_eq!(text(7), "7");
        assert_eq!(text(10), "10");
        assert_eq!(text(-1), "-1");
        assert_eq!(text(100_000), "100000");
    }

    #[test]
    fn output_has_no_digit_grouping() {
        assert_eq!(text(1_234_567_890), "1234567890");
        assert_eq!(text(-1_000_000), "-1000000");
    }

    #[test]
    fn the_largest_int_is_written_in_full() {
        assert_eq!(text(i64::MAX), "9223372036854775807");
    }

    #[test]
    fn the_smallest_int_fits_the_buffer_with_its_sign() {
        let written = IntText::new(i64::MIN);
        assert_eq!(written.as_bytes(), b"-9223372036854775808");
        assert_eq!(written.as_bytes().len(), MAX_INT_TEXT_LEN);
    }

    #[test]
    fn every_power_of_ten_round_trips() {
        let mut value: i64 = 1;
        loop {
            assert_eq!(text(value).parse::<i64>(), Ok(value));
            assert_eq!(text(-value).parse::<i64>(), Ok(-value));
            match value.checked_mul(10) {
                Some(next) => value = next,
                None => break,
            }
        }
    }
}
