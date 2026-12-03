use databuntu_core::Cell;

pub const MAX_CELL_BYTES: usize = 64 * 1024;
const TRUNCATED_PREFIX_BYTES: usize = 1024;

pub fn to_cell(value: Option<&str>) -> Cell {
    match value {
        None => Cell::Null,
        Some(text) if text.len() > MAX_CELL_BYTES => Cell::Truncated {
            prefix: text[..floor_char_boundary(text, TRUNCATED_PREFIX_BYTES)].to_owned(),
            total_len: text.len(),
        },
        Some(text) => Cell::Text(text.to_owned()),
    }
}

fn floor_char_boundary(text: &str, max: usize) -> usize {
    (0..=max.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_and_null_string_are_distinct() {
        assert_eq!(to_cell(None), Cell::Null);
        assert_eq!(to_cell(Some("NULL")), Cell::Text("NULL".into()));
        assert_eq!(to_cell(Some("")), Cell::Text(String::new()));
    }

    #[test]
    fn value_at_limit_is_kept_whole() {
        let text = "a".repeat(MAX_CELL_BYTES);
        assert_eq!(to_cell(Some(&text)), Cell::Text(text.clone()));
    }

    #[test]
    fn oversized_value_is_truncated_on_a_char_boundary() {
        let text = "ữ".repeat(MAX_CELL_BYTES);
        match to_cell(Some(&text)) {
            Cell::Truncated { prefix, total_len } => {
                assert_eq!(total_len, text.len());
                assert!(prefix.len() <= TRUNCATED_PREFIX_BYTES);
                assert!(prefix.len() > TRUNCATED_PREFIX_BYTES - 3);
                assert!(prefix.chars().all(|c| c == 'ữ'));
            }
            other => panic!("expected truncated cell, got {other:?}"),
        }
    }
}
