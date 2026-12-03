pub fn quote_ident(identifier: &str) -> String {
    format!("\"{}\"", identifier.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_identifier_is_quoted() {
        assert_eq!(quote_ident("users"), r#""users""#);
    }

    #[test]
    fn case_and_spaces_are_preserved() {
        assert_eq!(quote_ident("Monthly Summary"), r#""Monthly Summary""#);
    }

    #[test]
    fn embedded_double_quotes_are_doubled() {
        assert_eq!(quote_ident(r#"Note "quoted""#), r#""Note ""quoted""""#);
        assert_eq!(quote_ident(r#"""#), r#""""""#);
    }

    #[test]
    fn keywords_and_unicode_are_quoted_verbatim() {
        assert_eq!(quote_ident("select"), r#""select""#);
        assert_eq!(quote_ident("dữ_liệu"), r#""dữ_liệu""#);
    }

    #[test]
    fn injection_attempt_stays_inside_the_identifier() {
        assert_eq!(
            quote_ident(r#"x"; drop table t; --"#),
            r#""x""; drop table t; --""#
        );
    }
}
