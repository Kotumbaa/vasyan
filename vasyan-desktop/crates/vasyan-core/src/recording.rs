const MAX_DURATION_DIFFERENCE_MS: u64 = 5_000;
pub const DURATION_MISMATCH: &str = "Длительность записи отличается от каталога";

pub(crate) fn normalize_name(text: &str) -> String {
    let mut name = String::with_capacity(text.len());
    let mut separator = false;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            if separator {
                name.push(' ');
            }
            name.push(ch);
            separator = false;
        } else {
            separator = !name.is_empty();
        }
    }
    name
}

pub(crate) fn durations_match(expected_ms: u64, actual_ms: u64) -> bool {
    expected_ms > 0
        && actual_ms > 0
        && expected_ms.abs_diff(actual_ms) <= MAX_DURATION_DIFFERENCE_MS
}

pub(crate) fn check_duration(expected_ms: u64, actual_ms: u64) -> Result<(), String> {
    if expected_ms > 0 && actual_ms > 0 && !durations_match(expected_ms, actual_ms) {
        return Err(format!(
            "{DURATION_MISMATCH} ({expected_ms} мс и {actual_ms} мс)"
        ));
    }
    Ok(())
}
