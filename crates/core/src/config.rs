use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};

pub const DEFAULT_POSTGRES_PORT: u16 = 5432;
pub const DEFAULT_CONNECT_TIMEOUT_S: u32 = 10;
const MAX_CONNECT_TIMEOUT_S: u32 = 300;

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DriverKind {
    Postgres,
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SslMode {
    Disable,
    #[default]
    Prefer,
    Require,
    VerifyFull,
}

impl SslMode {
    pub fn parse(value: &str) -> CoreResult<Self> {
        match value {
            "disable" => Ok(Self::Disable),
            "prefer" => Ok(Self::Prefer),
            "require" => Ok(Self::Require),
            "verify-full" => Ok(Self::VerifyFull),
            other => Err(CoreError::invalid_config(format!(
                "unsupported sslmode '{other}' (expected disable, prefer, require or verify-full)"
            ))),
        }
    }
}

#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS), ts(export))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionConfig {
    pub id: Uuid,
    pub name: String,
    pub driver: DriverKind,
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    pub ssl_mode: SslMode,
    pub connect_timeout_s: u32,
}

pub struct ParsedUri {
    pub config: ConnectionConfig,
    pub password: Option<SecretString>,
}

impl ConnectionConfig {
    pub fn postgres(
        name: impl Into<String>,
        host: impl Into<String>,
        port: u16,
        database: impl Into<String>,
        user: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            driver: DriverKind::Postgres,
            host: host.into(),
            port,
            database: database.into(),
            user: user.into(),
            ssl_mode: SslMode::default(),
            connect_timeout_s: DEFAULT_CONNECT_TIMEOUT_S,
        }
    }

    pub fn same_target(&self, other: &Self) -> bool {
        self.driver == other.driver
            && self.host == other.host
            && self.port == other.port
            && self.database == other.database
            && self.user == other.user
            && self.ssl_mode == other.ssl_mode
            && self.connect_timeout_s == other.connect_timeout_s
    }

    pub fn validate(&self) -> CoreResult<()> {
        let required = [
            ("name", &self.name),
            ("host", &self.host),
            ("database", &self.database),
            ("user", &self.user),
        ];
        if let Some((field, _)) = required.iter().find(|(_, value)| value.trim().is_empty()) {
            return Err(CoreError::invalid_config(format!(
                "{field} must not be empty"
            )));
        }
        if self.port == 0 {
            return Err(CoreError::invalid_config(
                "port must be between 1 and 65535",
            ));
        }
        if !(1..=MAX_CONNECT_TIMEOUT_S).contains(&self.connect_timeout_s) {
            return Err(CoreError::invalid_config(format!(
                "connect timeout must be between 1 and {MAX_CONNECT_TIMEOUT_S} seconds"
            )));
        }
        Ok(())
    }

    pub fn from_uri(uri: &str) -> CoreResult<ParsedUri> {
        let url = Url::parse(uri.trim())
            .map_err(|e| CoreError::invalid_config(format!("invalid connection URI: {e}")))?;
        if !matches!(url.scheme(), "postgres" | "postgresql") {
            return Err(CoreError::invalid_config(format!(
                "unsupported URI scheme '{}' (expected postgres:// or postgresql://)",
                url.scheme()
            )));
        }

        let mut host = url.host_str().map(decode_host).transpose()?;
        let mut port = url.port();
        let mut user = Some(percent_decode(url.username())?).filter(|u| !u.is_empty());
        let mut database =
            Some(percent_decode(url.path().trim_start_matches('/'))?).filter(|d| !d.is_empty());
        let password = url
            .password()
            .map(percent_decode)
            .transpose()?
            .map(SecretString::from);
        let mut ssl_mode = SslMode::default();
        let mut connect_timeout_s = DEFAULT_CONNECT_TIMEOUT_S;

        for (key, value) in url.query_pairs() {
            let value = value.into_owned();
            match key.as_ref() {
                "host" => host = Some(value),
                "port" => port = Some(parse_number(&key, &value)?),
                "user" => user = Some(value),
                "dbname" => database = Some(value),
                "sslmode" => ssl_mode = SslMode::parse(&value)?,
                "connect_timeout" => connect_timeout_s = parse_number(&key, &value)?,
                _ => {}
            }
        }

        let host = host
            .filter(|h| !h.is_empty())
            .ok_or_else(|| CoreError::invalid_config("connection URI has no host"))?;
        let user = user.unwrap_or_else(|| "postgres".to_owned());
        let database = database.unwrap_or_else(|| user.clone());
        let mut config = Self::postgres(
            format!("{database}@{host}"),
            host,
            port.unwrap_or(DEFAULT_POSTGRES_PORT),
            database,
            user,
        );
        config.ssl_mode = ssl_mode;
        config.connect_timeout_s = connect_timeout_s;
        config.validate()?;
        Ok(ParsedUri { config, password })
    }
}

fn decode_host(raw: &str) -> CoreResult<String> {
    let host = raw.trim_start_matches('[').trim_end_matches(']');
    percent_decode(host)
}

fn parse_number<T: std::str::FromStr>(key: &str, value: &str) -> CoreResult<T> {
    value
        .parse()
        .map_err(|_| CoreError::invalid_config(format!("invalid {key} '{value}'")))
}

fn percent_decode(value: &str) -> CoreResult<String> {
    percent_encoding::percent_decode_str(value)
        .decode_utf8()
        .map(|decoded| decoded.into_owned())
        .map_err(|_| CoreError::invalid_config("URI component is not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use secrecy::ExposeSecret;

    use super::*;
    use crate::error::ErrorKind;

    fn parse(uri: &str) -> ParsedUri {
        ConnectionConfig::from_uri(uri).expect("valid uri")
    }

    fn parse_err(uri: &str) -> CoreError {
        match ConnectionConfig::from_uri(uri) {
            Ok(_) => panic!("expected error for {uri}"),
            Err(e) => e,
        }
    }

    #[test]
    fn full_uri_is_parsed_and_password_is_split_out() {
        let parsed = parse(
            "postgres://alice:s%40cret@db.example.com:6543/sales?sslmode=verify-full&connect_timeout=5",
        );
        let c = &parsed.config;
        assert_eq!(c.host, "db.example.com");
        assert_eq!(c.port, 6543);
        assert_eq!(c.database, "sales");
        assert_eq!(c.user, "alice");
        assert_eq!(c.ssl_mode, SslMode::VerifyFull);
        assert_eq!(c.connect_timeout_s, 5);
        assert_eq!(c.name, "sales@db.example.com");
        assert_eq!(c.driver, DriverKind::Postgres);
        let password = parsed.password.expect("password");
        assert_eq!(password.expose_secret(), "s@cret");
    }

    #[test]
    fn missing_port_database_and_sslmode_use_defaults() {
        let parsed = parse("postgresql://bob@localhost");
        assert_eq!(parsed.config.port, DEFAULT_POSTGRES_PORT);
        assert_eq!(parsed.config.database, "bob");
        assert_eq!(parsed.config.ssl_mode, SslMode::Prefer);
        assert_eq!(parsed.config.connect_timeout_s, DEFAULT_CONNECT_TIMEOUT_S);
        assert!(parsed.password.is_none());
    }

    #[test]
    fn missing_user_defaults_to_postgres() {
        let parsed = parse("postgres://localhost/app");
        assert_eq!(parsed.config.user, "postgres");
        assert_eq!(parsed.config.database, "app");
    }

    #[test]
    fn ipv6_host_brackets_are_removed() {
        let parsed = parse("postgres://u@[::1]:5433/d");
        assert_eq!(parsed.config.host, "::1");
        assert_eq!(parsed.config.port, 5433);
    }

    #[test]
    fn unicode_database_name_is_percent_decoded() {
        let parsed = parse("postgres://u@h/d%E1%BB%AF_li%E1%BB%87u");
        assert_eq!(parsed.config.database, "dữ_liệu");
    }

    #[test]
    fn query_parameters_override_uri_parts() {
        let parsed =
            parse("postgresql:///ignored?host=db.internal&port=6000&user=carol&dbname=reports");
        assert_eq!(parsed.config.host, "db.internal");
        assert_eq!(parsed.config.port, 6000);
        assert_eq!(parsed.config.user, "carol");
        assert_eq!(parsed.config.database, "reports");
    }

    #[test]
    fn unix_socket_directory_is_accepted_as_host() {
        let from_query = parse("postgres:///app?host=/var/run/postgresql");
        assert_eq!(from_query.config.host, "/var/run/postgresql");
        let encoded = parse("postgres://%2Fvar%2Frun%2Fpostgresql/app");
        assert_eq!(encoded.config.host, "/var/run/postgresql");
        assert_eq!(encoded.config.database, "app");
    }

    #[test]
    fn invalid_port_query_parameter_is_rejected() {
        assert_eq!(
            parse_err("postgres://u@h/d?port=99999").kind,
            ErrorKind::InvalidConfig
        );
    }

    #[test]
    fn unknown_sslmode_is_rejected() {
        let err = parse_err("postgres://u@h/d?sslmode=verify-ca");
        assert_eq!(err.kind, ErrorKind::InvalidConfig);
        assert!(err.message.contains("verify-ca"));
    }

    #[test]
    fn wrong_scheme_is_rejected() {
        let err = parse_err("mysql://u@h/d");
        assert_eq!(err.kind, ErrorKind::InvalidConfig);
    }

    #[test]
    fn garbage_is_rejected() {
        assert_eq!(parse_err("not a uri").kind, ErrorKind::InvalidConfig);
        assert_eq!(
            parse_err("postgres://u@h/d?connect_timeout=abc").kind,
            ErrorKind::InvalidConfig
        );
        assert_eq!(
            parse_err("postgres://u@h/d?connect_timeout=0").kind,
            ErrorKind::InvalidConfig
        );
        assert_eq!(
            parse_err("postgres://u@h/d%FF").kind,
            ErrorKind::InvalidConfig
        );
    }

    #[test]
    fn validate_rejects_blank_fields_and_zero_port() {
        let ok = ConnectionConfig::postgres("n", "h", 5432, "d", "u");
        assert!(ok.validate().is_ok());

        let mut blank_host = ok.clone();
        blank_host.host = "  ".into();
        assert!(blank_host.validate().unwrap_err().message.contains("host"));

        let mut zero_port = ok.clone();
        zero_port.port = 0;
        assert!(zero_port.validate().unwrap_err().message.contains("port"));

        let mut blank_name = ok.clone();
        blank_name.name = String::new();
        assert!(blank_name.validate().unwrap_err().message.contains("name"));

        let mut huge_timeout = ok;
        huge_timeout.connect_timeout_s = 301;
        assert!(
            huge_timeout
                .validate()
                .unwrap_err()
                .message
                .contains("timeout")
        );
    }

    #[test]
    fn config_round_trips_through_json_without_password() {
        let config = ConnectionConfig::postgres("n", "h", 5432, "d", "u");
        let json = serde_json::to_string(&config).expect("serialize");
        assert!(!json.contains("password"));
        assert!(json.contains(r#""ssl_mode":"prefer""#));
        let back: ConnectionConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back, config);
    }

    #[test]
    fn same_target_ignores_only_the_display_name() {
        let a = ConnectionConfig::postgres("a", "h", 5432, "d", "u");
        let mut renamed = a.clone();
        renamed.name = "b".into();
        assert!(a.same_target(&renamed));
        let mut moved = a.clone();
        moved.host = "other".into();
        assert!(!a.same_target(&moved));
    }

    #[test]
    fn ssl_mode_parse_accepts_supported_values() {
        assert_eq!(SslMode::parse("disable").expect("ok"), SslMode::Disable);
        assert_eq!(SslMode::parse("require").expect("ok"), SslMode::Require);
        assert!(SslMode::parse("allow").is_err());
    }
}
