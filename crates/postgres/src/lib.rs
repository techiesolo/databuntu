pub const DEFAULT_PORT: u16 = 5432;

pub fn application_name() -> &'static str {
    databuntu_core::APP_NAME
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn application_name_comes_from_core() {
        assert_eq!(application_name(), "databuntu");
    }
}
