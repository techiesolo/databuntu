use std::time::Duration;

use async_trait::async_trait;
use databuntu_core::{
    APP_NAME, ConnectionConfig, CoreError, CoreResult, Driver, DriverKind, ErrorKind, Session,
    SslMode,
};
use secrecy::{ExposeSecret, SecretString};
use tokio_postgres::config::SslMode as PgSslMode;

use crate::errors::map_error;
use crate::session::PgSession;
use crate::tls::connector;

#[derive(Debug, Default, Clone, Copy)]
pub struct PgDriver;

impl PgDriver {
    pub async fn connect_session(
        &self,
        config: &ConnectionConfig,
        password: Option<SecretString>,
    ) -> CoreResult<PgSession> {
        config.validate()?;
        if config.driver != DriverKind::Postgres {
            return Err(CoreError::invalid_config(
                "connection is not a PostgreSQL connection",
            ));
        }

        let mut pg = tokio_postgres::Config::new();
        pg.host(&config.host)
            .port(config.port)
            .dbname(&config.database)
            .user(&config.user)
            .application_name(APP_NAME)
            .ssl_mode(match config.ssl_mode {
                SslMode::Disable => PgSslMode::Disable,
                SslMode::Prefer => PgSslMode::Prefer,
                SslMode::Require | SslMode::VerifyFull => PgSslMode::Require,
            });
        if let Some(password) = &password {
            pg.password(password.expose_secret());
        }

        let tls = connector(config.ssl_mode)?;
        let timeout = Duration::from_secs(u64::from(config.connect_timeout_s));
        let (client, connection) = tokio::time::timeout(timeout, pg.connect(tls.clone()))
            .await
            .map_err(|_| {
                CoreError::new(
                    ErrorKind::Timeout,
                    format!(
                        "connection to {}:{} timed out after {}s",
                        config.host, config.port, config.connect_timeout_s
                    ),
                )
            })?
            .map_err(map_error)?;
        tokio::spawn(async move {
            if let Err(err) = connection.await {
                tracing::debug!(error = %err, "postgres connection closed with error");
            }
        });

        PgSession::start(client, tls, config.database.clone()).await
    }
}

#[async_trait]
impl Driver for PgDriver {
    async fn connect(
        &self,
        config: &ConnectionConfig,
        password: Option<SecretString>,
    ) -> CoreResult<Box<dyn Session>> {
        Ok(Box::new(self.connect_session(config, password).await?))
    }
}
