pub const APP_NAME: &str = "databuntu";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_is_lowercase_identifier() {
        assert!(APP_NAME.chars().all(|c| c.is_ascii_lowercase()));
    }
}
