//! The database schema that holds the tables of one service.

use core::fmt;

/// The name of the `PostgreSQL` schema that a service owns.
///
/// The crate writes the name into its SQL text, because an identifier cannot be a bind parameter.
/// The grammar therefore refuses everything that would need quoting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaName(String);

/// A schema name that the crate refuses to write into SQL.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("a schema name has 1 to 63 characters of a-z, 0-9 and _, and does not start with a digit")]
pub struct SchemaNameError;

impl SchemaName {
    /// Checks a schema name.
    ///
    /// # Errors
    ///
    /// [`SchemaNameError`] when the name would need quoting in SQL.
    pub fn parse(raw: &str) -> Result<Self, SchemaNameError> {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let starts_well = raw.chars().next().is_some_and(|c| !c.is_ascii_digit());
        if starts_well && raw.len() <= 63 && raw.chars().all(allowed) {
            Ok(Self(raw.to_owned()))
        } else {
            Err(SchemaNameError)
        }
    }

    /// The definition of the `outbox` and `inbox` tables in this schema.
    ///
    /// A service copies the text into its own schema definition. The crate never applies it.
    #[must_use]
    pub fn table_definitions(&self) -> String {
        self.in_sql(include_str!("../sql/messaging.sql"))
    }

    /// Replaces the `{schema}` placeholder of a statement of this crate.
    pub(crate) fn in_sql(&self, statement: &str) -> String {
        statement.replace("{schema}", &self.0)
    }
}

impl fmt::Display for SchemaName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}
