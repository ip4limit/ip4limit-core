use std::env;
use std::str::FromStr;

/// Determines whether over-limit requests are rejected or only observed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    Observe,
    Enforce,
}

impl Mode {
    /// Reports whether over-limit requests should receive `429` responses.
    #[must_use]
    pub const fn enforces(self) -> bool {
        matches!(self, Self::Enforce)
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "observe" => Ok(Self::Observe),
            "enforce" => Ok(Self::Enforce),
            _ => Err(format!(
                "expected \"observe\" or \"enforce\", got {value:?}"
            )),
        }
    }
}

/// Startup configuration loaded from environment variables.
#[derive(Clone)]
pub struct Config {
    pub limit: u64,
    pub interval: u64,
    pub port: u16,
    pub mode: Mode,
    pub blocked_webhook_url: Option<String>,
}

impl Config {
    /// Loads and validates the process configuration.
    ///
    /// # Returns
    ///
    /// A validated configuration with `PORT` defaulting to `3000` and
    /// `MODE` defaulting to `enforce`.
    ///
    /// # Errors
    ///
    /// Returns a readable error when a required variable is absent, a value
    /// cannot be parsed, or `INTERVAL` is zero.
    pub fn from_env() -> Result<Self, String> {
        let limit = required_env("LIMIT")?;
        let interval = required_env("INTERVAL")?;
        let port = optional_env("PORT", 3000)?;
        let mode = optional_env("MODE", Mode::Enforce)?;
        let blocked_webhook_url = optional_string_env("BLOCKED_WEBHOOK_URL")?;

        if interval == 0 {
            return Err("INTERVAL must be greater than zero".to_owned());
        }

        Ok(Self {
            limit,
            interval,
            port,
            mode,
            blocked_webhook_url,
        })
    }
}

/// Reads an optional non-empty string environment variable.
///
/// # Arguments
///
/// * `name` - Name of the environment variable.
///
/// # Returns
///
/// `Some` containing the value, or `None` when the variable is absent.
///
/// # Errors
///
/// Returns an error when the variable is not Unicode or is empty.
fn optional_string_env(name: &str) -> Result<Option<String>, String> {
    match env::var(name) {
        Ok(value) if value.trim().is_empty() => Err(format!("{name} must not be empty")),
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(error) => Err(format!("invalid {name}: {error}")),
    }
}

/// Reads and parses a required environment variable.
///
/// # Arguments
///
/// * `name` - Name of the environment variable.
///
/// # Returns
///
/// The parsed value.
///
/// # Errors
///
/// Returns an error when the variable is missing, not Unicode, or invalid for
/// the requested type.
fn required_env<T>(name: &str) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let value = match env::var(name) {
        Ok(value) => value,
        Err(env::VarError::NotPresent) => return Err(format!("{name} is required")),
        Err(error) => return Err(format!("invalid {name}: {error}")),
    };
    value
        .parse()
        .map_err(|error| format!("invalid {name} value {value:?}: {error}"))
}

/// Reads and parses an optional environment variable.
///
/// # Arguments
///
/// * `name` - Name of the environment variable.
/// * `default` - Value returned when the variable is absent.
///
/// # Returns
///
/// The parsed value or `default` when the variable is absent.
///
/// # Errors
///
/// Returns an error when the variable is not Unicode or invalid for the
/// requested type.
fn optional_env<T>(name: &str, default: T) -> Result<T, String>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    match env::var(name) {
        Ok(value) => value
            .parse()
            .map_err(|error| format!("invalid {name} value {value:?}: {error}")),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(format!("invalid {name}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::Mode;

    #[test]
    fn mode_accepts_supported_values() {
        assert_eq!("observe".parse(), Ok(Mode::Observe));
        assert_eq!("enforce".parse(), Ok(Mode::Enforce));
    }

    #[test]
    fn mode_rejects_unknown_values() {
        let error = "disabled"
            .parse::<Mode>()
            .expect_err("unknown mode should fail");
        assert!(error.contains("observe"));
        assert!(error.contains("enforce"));
        assert!(error.contains("disabled"));
    }
}
