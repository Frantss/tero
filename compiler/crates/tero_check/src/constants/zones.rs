use super::zones_data::IDENTIFIERS;

pub(super) fn canonical(name: &str) -> Option<String> {
    if let Some(found) = IDENTIFIERS
        .iter()
        .find(|identifier| identifier.eq_ignore_ascii_case(name))
    {
        return Some((*found).to_string());
    }
    fixed_offset(name)
}

fn fixed_offset(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    let sign = match bytes.first()? {
        b'+' => '+',
        b'-' => '-',
        _ => return None,
    };
    let digits: Vec<u8> = bytes[1..]
        .iter()
        .copied()
        .filter(|byte| *byte != b':')
        .collect();
    let colons = bytes.len() - 1 - digits.len();
    let well_formed = digits.iter().all(u8::is_ascii_digit)
        && match (digits.len(), colons) {
            (2, 0) | (4, 0) => true,
            (4, 1) => bytes.get(3) == Some(&b':'),
            _ => false,
        };
    if !well_formed {
        return None;
    }
    let hours = u32::from(digits[0] - b'0') * 10 + u32::from(digits[1] - b'0');
    let minutes = if digits.len() == 4 {
        u32::from(digits[2] - b'0') * 10 + u32::from(digits[3] - b'0')
    } else {
        0
    };
    (hours < 24 && minutes < 60).then(|| format!("{sign}{hours:02}:{minutes:02}"))
}
