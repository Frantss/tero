use tero_abi::{VIEW_MAX_LEN, View, search, trim};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};

const MAXIMUM_CAPTURES: usize = 32;
const PIECE_WORDS: u32 = 3;

fn is_boundary(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

fn code_point_count(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&byte| is_boundary(byte)).count()
}

fn byte_offset_of(bytes: &[u8], index: usize) -> usize {
    let mut seen = 0;
    for (offset, &byte) in bytes.iter().enumerate() {
        if is_boundary(byte) {
            if seen == index {
                return offset;
            }
            seen += 1;
        }
    }
    bytes.len()
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    haystack[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|position| position + from)
}

fn sub_view(view: View, from: usize, to: usize) -> View {
    if to <= from {
        return View::EMPTY;
    }
    View {
        address: view.address + from as u32,
        len: (to - from) as u32,
        at_storage_start: view.at_storage_start && from == 0,
    }
}

fn character_length(byte: u8) -> usize {
    match byte {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

impl<P: Platform> Runtime<P> {
    fn text(&self, view: View) -> &[u8] {
        if view.len == 0 {
            &[]
        } else {
            self.platform.bytes(view.address, view.len)
        }
    }

    fn utf8(&self, view: View) -> Result<&str, Stop> {
        core::str::from_utf8(self.text(view)).map_err(|_| Stop::corrupt())
    }

    pub(crate) fn text_storage(&self, length: u64, site: i32) -> Result<View, Stop> {
        let length = u32::try_from(length)
            .ok()
            .filter(|&length| length <= VIEW_MAX_LEN)
            .ok_or(Stop::out_of_memory(site))?;
        self.storage_allocate(1, length, site)
    }

    pub fn string_length(&self, view: View) -> i64 {
        code_point_count(self.text(view)) as i64
    }

    pub fn string_slice(&self, view: View, start: i64, end: i64) -> View {
        let bytes = self.text(view);
        let count = code_point_count(bytes) as i64;
        let start = start.clamp(0, count);
        let end = end.clamp(start, count);
        if end == start {
            return View::EMPTY;
        }
        let from = byte_offset_of(bytes, start as usize);
        let to = byte_offset_of(bytes, end as usize);
        sub_view(view, from, to)
    }

    pub fn string_search(&self, text: View, part: View, mode: i32) -> bool {
        let haystack = self.text(text);
        let needle = self.text(part);
        match mode {
            search::STARTS_WITH => haystack.starts_with(needle),
            search::ENDS_WITH => haystack.ends_with(needle),
            _ => find(haystack, needle, 0).is_some(),
        }
    }

    pub fn string_trim(&self, view: View, mode: i32) -> Result<View, Stop> {
        let text = self.utf8(view)?;
        let trimmed = match mode {
            trim::START => text.trim_start(),
            trim::END => text.trim_end(),
            _ => text.trim(),
        };
        let from = trimmed.as_ptr() as usize - text.as_ptr() as usize;
        Ok(sub_view(view, from, from + trimmed.len()))
    }

    fn string_views(&self, count: usize, site: i32) -> Result<View, Stop> {
        let count = u32::try_from(count).map_err(|_| Stop::out_of_memory(site))?;
        self.storage_allocate(8, count, site)
    }

    fn store_view(&self, array: View, index: usize, view: View) {
        self.platform
            .store_wide(array.address + index as u32 * 8, view.pack() as u64);
    }

    pub fn string_code_points(&self, view: View, site: i32) -> Result<View, Stop> {
        let count = code_point_count(self.text(view));
        let parts = self.string_views(count, site)?;
        let bytes = self.text(view);
        let mut offset = 0;
        for index in 0..count {
            let length = character_length(bytes[offset]);
            self.store_view(
                parts,
                index,
                sub_view(view, offset, offset + length).clear_start(),
            );
            offset += length;
        }
        Ok(parts)
    }

    pub fn string_split(&self, text: View, separator: View, site: i32) -> Result<View, Stop> {
        if separator.len == 0 {
            if text.len == 0 {
                let parts = self.string_views(1, site)?;
                self.store_view(parts, 0, View::EMPTY);
                return Ok(parts);
            }
            return self.string_code_points(text, site);
        }
        let bytes = self.text(text);
        let needle = self.text(separator);
        let mut count = 1;
        let mut from = 0;
        while let Some(position) = find(bytes, needle, from) {
            count += 1;
            from = position + needle.len();
        }
        let parts = self.string_views(count, site)?;
        let bytes = self.text(text);
        let needle = self.text(separator);
        let mut index = 0;
        let mut start = 0;
        while let Some(position) = find(bytes, needle, start) {
            self.store_view(parts, index, sub_view(text, start, position).clear_start());
            index += 1;
            start = position + needle.len();
        }
        self.store_view(
            parts,
            index,
            sub_view(text, start, bytes.len()).clear_start(),
        );
        Ok(parts)
    }

    pub fn string_join(&self, items: View, separator: View, site: i32) -> Result<View, Stop> {
        if items.len == 0 {
            return Ok(View::EMPTY);
        }
        let item =
            |index: u32| View::unpack(self.platform.load_wide(items.address + index * 8) as i64);
        let mut total = u64::from(separator.len) * u64::from(items.len - 1);
        for index in 0..items.len {
            total += u64::from(item(index).len);
        }
        let joined = self.text_storage(total, site)?;
        let mut cursor = joined.address;
        for index in 0..items.len {
            if index > 0 {
                self.copy_text(separator, &mut cursor);
            }
            self.copy_text(item(index), &mut cursor);
        }
        Ok(joined)
    }

    fn copy_text(&self, from: View, cursor: &mut u32) {
        if from.len > 0 {
            self.platform.copy_within(from.address, *cursor, from.len);
            *cursor += from.len;
        }
    }

    fn put_text(&self, text: &str, cursor: &mut u32) {
        self.platform.store_bytes(*cursor, text.as_bytes());
        *cursor += text.len() as u32;
    }

    pub fn string_case(&self, view: View, upper: bool, site: i32) -> Result<View, Stop> {
        if view.len == 0 {
            return Ok(View::EMPTY);
        }
        let mut length: u64 = 0;
        for_each_cased(self.utf8(view)?, upper, |character| {
            length += character.len_utf8() as u64
        });
        let cased = self.text_storage(length, site)?;
        let mut cursor = cased.address;
        let mut buffer = [0u8; 4];
        for_each_cased(self.utf8(view)?, upper, |character| {
            self.put_text(character.encode_utf8(&mut buffer), &mut cursor)
        });
        Ok(cased)
    }

    pub fn string_replace(
        &self,
        text: View,
        part: View,
        with: View,
        site: i32,
    ) -> Result<View, Stop> {
        let bytes = self.text(text);
        let needle = self.text(part);
        let mut total: u64 = 0;
        for_each_segment(bytes, needle, |kept, replaced| {
            total += kept.len() as u64;
            if replaced {
                total += u64::from(with.len);
            }
        });
        let replaced_text = self.text_storage(total, site)?;
        let bytes = self.text(text);
        let needle = self.text(part);
        let mut cursor = replaced_text.address;
        let base = text.address;
        for_each_segment(bytes, needle, |kept, replaced| {
            if !kept.is_empty() {
                let from = kept.as_ptr() as usize - bytes.as_ptr() as usize;
                self.platform
                    .copy_within(base + from as u32, cursor, kept.len() as u32);
                cursor += kept.len() as u32;
            }
            if replaced {
                self.copy_text(with, &mut cursor);
            }
        });
        Ok(replaced_text)
    }

    pub fn string_repeat(&self, text: View, count: i64, site: i32) -> Result<View, Stop> {
        if count <= 0 || text.len == 0 {
            return Ok(View::EMPTY);
        }
        let total = u64::from(text.len).saturating_mul(count as u64);
        let repeated = self.text_storage(total, site)?;
        let mut cursor = repeated.address;
        for _ in 0..count {
            self.copy_text(text, &mut cursor);
        }
        Ok(repeated)
    }

    pub fn string_match_template(
        &self,
        value: View,
        pieces: u32,
        count: u32,
        site: i32,
    ) -> Result<Option<View>, Stop> {
        let mut captures = [(0u32, 0u32); MAXIMUM_CAPTURES];
        let capture_count = (0..count)
            .filter(|&index| {
                self.platform.load(pieces + index * PIECE_WORDS * 4) == tero_abi::TEMPLATE_CAPTURE
            })
            .count();
        if capture_count > MAXIMUM_CAPTURES {
            return Err(Stop::Internal(tero_abi::InternalError::NotImplemented));
        }
        let matched = self.match_pieces(self.text(value), pieces, count, 0, 0, 0, &mut captures);
        if !matched {
            return Ok(None);
        }
        let parts = self.string_views(capture_count, site)?;
        for (index, &(from, to)) in captures[..capture_count].iter().enumerate() {
            self.store_view(
                parts,
                index,
                sub_view(value, from as usize, to as usize).clear_start(),
            );
        }
        Ok(Some(parts))
    }

    #[allow(clippy::too_many_arguments)]
    fn match_pieces(
        &self,
        text: &[u8],
        pieces: u32,
        count: u32,
        piece: u32,
        position: usize,
        captured: usize,
        captures: &mut [(u32, u32); MAXIMUM_CAPTURES],
    ) -> bool {
        if piece == count {
            return position == text.len();
        }
        let record = pieces + piece * PIECE_WORDS * 4;
        let kind = self.platform.load(record);
        let literal = |index: u32| {
            let record = pieces + index * PIECE_WORDS * 4;
            self.platform.bytes(
                record.wrapping_add(self.platform.load(record + 4)),
                self.platform.load(record + 8),
            )
        };
        if kind != tero_abi::TEMPLATE_CAPTURE {
            let expected = literal(piece);
            return text[position..].starts_with(expected)
                && self.match_pieces(
                    text,
                    pieces,
                    count,
                    piece + 1,
                    position + expected.len(),
                    captured,
                    captures,
                );
        }
        if piece + 1 == count {
            captures[captured] = (position as u32, text.len() as u32);
            return true;
        }
        let next = literal(piece + 1);
        let mut from = position;
        while let Some(found) = find(text, next, from) {
            captures[captured] = (position as u32, found as u32);
            if self.match_pieces(
                text,
                pieces,
                count,
                piece + 1,
                found,
                captured + 1,
                captures,
            ) {
                return true;
            }
            from = found + 1;
        }
        false
    }
}

trait ClearStart {
    fn clear_start(self) -> Self;
}

impl ClearStart for View {
    fn clear_start(self) -> View {
        View {
            at_storage_start: false,
            ..self
        }
    }
}

fn for_each_segment(bytes: &[u8], needle: &[u8], mut visit: impl FnMut(&[u8], bool)) {
    if needle.is_empty() {
        let mut offset = 0;
        while offset < bytes.len() {
            let length = character_length(bytes[offset]);
            visit(&[], true);
            visit(&bytes[offset..offset + length], false);
            offset += length;
        }
        visit(&[], true);
        return;
    }
    let mut start = 0;
    while let Some(position) = find(bytes, needle, start) {
        visit(&bytes[start..position], true);
        start = position + needle.len();
    }
    visit(&bytes[start..], false);
}

fn for_each_cased(text: &str, upper: bool, mut visit: impl FnMut(char)) {
    for (offset, character) in text.char_indices() {
        if upper {
            character.to_uppercase().for_each(&mut visit);
        } else if character == '\u{3A3}' {
            let before = text[..offset]
                .chars()
                .next_back()
                .is_some_and(char::is_alphabetic);
            let after = text[offset + character.len_utf8()..]
                .chars()
                .next()
                .is_some_and(char::is_alphabetic);
            visit(if before && !after {
                '\u{3C2}'
            } else {
                '\u{3C3}'
            });
        } else {
            character.to_lowercase().for_each(&mut visit);
        }
    }
}

#[cfg(test)]
mod tests {
    use tero_abi::{NO_SITE, TEMPLATE_CAPTURE, TEMPLATE_TEXT};

    use super::*;
    use crate::testing::{TestPlatform, runtime};

    fn started() -> Runtime<TestPlatform> {
        let runtime = runtime(2, 256);
        runtime.start_main_task().expect("task started");
        let saved = runtime.main_task_block() + crate::task::REGISTERS;
        runtime.copy_registers(saved, runtime.registers_address());
        runtime
    }

    fn string(runtime: &Runtime<TestPlatform>, text: &str) -> View {
        if text.is_empty() {
            return View::EMPTY;
        }
        let view = runtime
            .storage_allocate(1, text.len() as u32, NO_SITE)
            .expect("storage");
        runtime.platform.store_bytes(view.address, text.as_bytes());
        view
    }

    fn read(runtime: &Runtime<TestPlatform>, view: View) -> String {
        String::from_utf8(runtime.text(view).to_vec()).expect("utf-8")
    }

    fn parts(runtime: &Runtime<TestPlatform>, array: View) -> Vec<String> {
        (0..array.len)
            .map(|index| {
                read(
                    runtime,
                    View::unpack(runtime.platform.load_wide(array.address + index * 8) as i64),
                )
            })
            .collect()
    }

    fn array_of(runtime: &Runtime<TestPlatform>, items: &[&str]) -> View {
        let array = runtime
            .storage_allocate(8, items.len() as u32, NO_SITE)
            .expect("array");
        for (index, item) in items.iter().enumerate() {
            let view = string(runtime, item);
            runtime
                .platform
                .store_wide(array.address + index as u32 * 8, view.pack() as u64);
        }
        array
    }

    #[test]
    fn length_counts_code_points() {
        let runtime = started();
        assert_eq!(runtime.string_length(string(&runtime, "año")), 3);
        assert_eq!(runtime.string_length(string(&runtime, "a\u{1F600}b")), 3);
        assert_eq!(runtime.string_length(View::EMPTY), 0);
    }

    #[test]
    fn a_slice_counts_code_points_and_clamps() {
        let runtime = started();
        let text = string(&runtime, "año nuevo");
        let slice = |start, end| read(&runtime, runtime.string_slice(text, start, end));
        assert_eq!(slice(1, 3), "ño");
        assert_eq!(slice(-4, 3), "año");
        assert_eq!(slice(4, 99), "nuevo");
        assert_eq!(slice(5, 5), "");
        assert_eq!(slice(5, 2), "");
        assert_eq!(slice(40, 50), "");
        assert_eq!(runtime.string_slice(text, 1, 3).address, text.address + 1);
    }

    #[test]
    fn search_finds_a_part_a_prefix_and_a_suffix() {
        let runtime = started();
        let text = string(&runtime, "invoice_42");
        let part = |text: &str| string(&runtime, text);
        assert!(runtime.string_search(text, part("ice_"), search::CONTAINS));
        assert!(!runtime.string_search(text, part("ICE"), search::CONTAINS));
        assert!(runtime.string_search(text, part("inv"), search::STARTS_WITH));
        assert!(!runtime.string_search(text, part("nv"), search::STARTS_WITH));
        assert!(runtime.string_search(text, part("_42"), search::ENDS_WITH));
        assert!(runtime.string_search(text, View::EMPTY, search::CONTAINS));
        assert!(runtime.string_search(View::EMPTY, View::EMPTY, search::ENDS_WITH));
    }

    #[test]
    fn code_points_are_one_string_each() {
        let runtime = started();
        let points = runtime
            .string_code_points(string(&runtime, "año"), NO_SITE)
            .expect("points");
        assert_eq!(parts(&runtime, points), vec!["a", "ñ", "o"]);
        assert_eq!(
            runtime.string_code_points(View::EMPTY, NO_SITE),
            Ok(View::EMPTY)
        );
    }

    #[test]
    fn split_gives_one_more_part_than_there_are_separators() {
        let runtime = started();
        let split = |text: &str, separator: &str| {
            let text = string(&runtime, text);
            let separator = string(&runtime, separator);
            parts(
                &runtime,
                runtime
                    .string_split(text, separator, NO_SITE)
                    .expect("split"),
            )
        };
        assert_eq!(split("", ","), vec![""]);
        assert_eq!(split("a,,b", ","), vec!["a", "", "b"]);
        assert_eq!(split("a, b", ", "), vec!["a", "b"]);
        assert_eq!(split(",a,", ","), vec!["", "a", ""]);
        assert_eq!(split("añ", ""), vec!["a", "ñ"]);
        assert_eq!(split("", ""), vec![""]);
    }

    #[test]
    fn join_puts_the_separator_between_each_two_items() {
        let runtime = started();
        let separator = string(&runtime, ", ");
        let joined = |items: &[&str]| {
            let array = array_of(&runtime, items);
            read(
                &runtime,
                runtime
                    .string_join(array, separator, NO_SITE)
                    .expect("joined"),
            )
        };
        assert_eq!(joined(&[]), "");
        assert_eq!(joined(&["a"]), "a");
        assert_eq!(joined(&["a", "", "c"]), "a, , c");
    }

    #[test]
    fn trim_removes_unicode_white_space_without_copying() {
        let runtime = started();
        let text = string(&runtime, " \t\u{3000}ab c\u{A0}\n");
        let trimmed = |mode| read(&runtime, runtime.string_trim(text, mode).expect("trimmed"));
        assert_eq!(trimmed(trim::BOTH), "ab c");
        assert_eq!(trimmed(trim::START), "ab c\u{A0}\n");
        assert_eq!(trimmed(trim::END), " \t\u{3000}ab c");
        assert_eq!(
            runtime.string_trim(string(&runtime, "  "), trim::BOTH),
            Ok(View::EMPTY)
        );
    }

    #[test]
    fn case_mappings_can_change_the_length() {
        let runtime = started();
        let case = |text: &str, upper| {
            let text = string(&runtime, text);
            read(
                &runtime,
                runtime.string_case(text, upper, NO_SITE).expect("cased"),
            )
        };
        assert_eq!(case("straße", true), "STRASSE");
        assert_eq!(case("ÁRBOL Ñ", false), "árbol ñ");
        assert_eq!(case("ΟΔΥΣΣΕΥΣ", false), "οδυσσευς");
        assert_eq!(case("", true), "");
    }

    #[test]
    fn replace_goes_left_to_right_without_overlaps() {
        let runtime = started();
        let replace = |text: &str, part: &str, with: &str| {
            let (text, part, with) = (
                string(&runtime, text),
                string(&runtime, part),
                string(&runtime, with),
            );
            read(
                &runtime,
                runtime
                    .string_replace(text, part, with, NO_SITE)
                    .expect("replaced"),
            )
        };
        assert_eq!(replace("aaaa", "aa", "b"), "bb");
        assert_eq!(replace("a-b-c", "-", ""), "abc");
        assert_eq!(replace("abc", "x", "y"), "abc");
        assert_eq!(replace("añ", "", "-"), "-a-ñ-");
        assert_eq!(replace("", "", "-"), "-");
    }

    #[test]
    fn repeat_gives_empty_text_for_a_count_of_zero_or_less() {
        let runtime = started();
        let text = string(&runtime, "ab");
        let repeat = |count| {
            read(
                &runtime,
                runtime.string_repeat(text, count, NO_SITE).expect("ok"),
            )
        };
        assert_eq!(repeat(3), "ababab");
        assert_eq!(repeat(0), "");
        assert_eq!(repeat(-2), "");
        assert_eq!(
            runtime.string_repeat(text, i64::MAX, 4),
            Err(Stop::out_of_memory(4))
        );
    }

    fn template(runtime: &Runtime<TestPlatform>, pieces: &[(u32, &str)]) -> u32 {
        let block = runtime
            .allocate_block(pieces.len() as u32 * 12, NO_SITE)
            .expect("block");
        for (index, (kind, text)) in pieces.iter().enumerate() {
            let literal = string(runtime, text);
            let record = block + index as u32 * 12;
            runtime.platform.store(record, *kind);
            runtime
                .platform
                .store(record + 4, literal.address.wrapping_sub(record));
            runtime.platform.store(record + 8, text.len() as u32);
        }
        block
    }

    fn matched(
        runtime: &Runtime<TestPlatform>,
        pieces: &[(u32, &str)],
        text: &str,
    ) -> Option<Vec<String>> {
        let block = template(runtime, pieces);
        let value = string(runtime, text);
        runtime
            .string_match_template(value, block, pieces.len() as u32, NO_SITE)
            .expect("matched")
            .map(|captures| parts(runtime, captures))
    }

    #[test]
    fn a_template_binds_each_placeholder_to_the_shortest_text() {
        let runtime = started();
        let pieces = [
            (TEMPLATE_TEXT, "inv_"),
            (TEMPLATE_CAPTURE, ""),
            (TEMPLATE_TEXT, "-"),
            (TEMPLATE_CAPTURE, ""),
        ];
        assert_eq!(
            matched(&runtime, &pieces, "inv_12-7-9"),
            Some(vec!["12".to_string(), "7-9".to_string()])
        );
        assert_eq!(matched(&runtime, &pieces, "inv_12"), None);
        assert_eq!(matched(&runtime, &pieces, "bill_12-7"), None);
    }

    #[test]
    fn a_placeholder_may_match_empty_text() {
        let runtime = started();
        let pieces = [(TEMPLATE_TEXT, "inv_"), (TEMPLATE_CAPTURE, "")];
        assert_eq!(
            matched(&runtime, &pieces, "inv_"),
            Some(vec![String::new()])
        );
    }

    #[test]
    fn a_final_text_piece_must_end_the_value() {
        let runtime = started();
        let pieces = [(TEMPLATE_CAPTURE, ""), (TEMPLATE_TEXT, ".tero")];
        assert_eq!(
            matched(&runtime, &pieces, "a.tero.tero"),
            Some(vec!["a.tero".to_string()])
        );
        assert_eq!(matched(&runtime, &pieces, "a.tero.x"), None);
    }

    #[test]
    fn a_middle_text_piece_backtracks_to_let_the_rest_match() {
        let runtime = started();
        let pieces = [
            (TEMPLATE_CAPTURE, ""),
            (TEMPLATE_TEXT, "-"),
            (TEMPLATE_CAPTURE, ""),
            (TEMPLATE_TEXT, "-c"),
        ];
        assert_eq!(
            matched(&runtime, &pieces, "1-2-3-c"),
            Some(vec!["1".to_string(), "2-3".to_string()])
        );
        assert_eq!(matched(&runtime, &pieces, "1-2-3"), None);
    }
}
