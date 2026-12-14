use std::path::PathBuf;

/// Errors of the app database. The messages of this type never contain setting values; the serde_json
/// error inside [`Error::SettingValue`] may quote part of one. Settings never hold secrets (R6).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("could not create the app data directory {path}")]
    CreateDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("SQLite error in the app database")]
    Sqlite(#[from] rusqlite::Error),

    #[error("{path} is not a Noila database")]
    NotNoilaDatabase { path: PathBuf },

    #[error("the app database has the invalid schema version {found}")]
    InvalidSchemaVersion { found: i64 },

    #[error(
        "the app database has schema version {found}, but this version of Noila supports only up to \
         {supported}: it was written by a newer version of Noila"
    )]
    NewerSchema { found: u32, supported: u32 },

    #[error("migration {version} ({name}) of the app database failed")]
    Migration {
        version: u32,
        name: &'static str,
        #[source]
        source: rusqlite::Error,
    },

    #[error("invalid setting key {key:?}")]
    InvalidSettingKey { key: String },

    #[error("the setting key {key:?} names a secret; secrets belong in the credential store")]
    SecretSettingKey { key: String },

    #[error("the value of setting {key:?} could not be converted")]
    SettingValue {
        key: String,
        #[source]
        source: serde_json::Error,
    },

    #[error("there is no connection with the ID {id}")]
    ConnectionNotFound { id: String },

    #[error("there is no connection group with the ID {id}")]
    GroupNotFound { id: String },

    #[error("a connection group named {name:?} already exists")]
    GroupNameTaken { name: String },
}

pub type Result<T> = std::result::Result<T, Error>;
