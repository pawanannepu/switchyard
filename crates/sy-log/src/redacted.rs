//! `Redacted<T>`: a value that never prints.

use std::fmt;

/// A secret value. `Debug` and `Display` print `[redacted]`, and it is not
/// `Serialize`, so it can't slip into a log line or a DTO.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub struct Redacted<T>(T);

impl<T> Redacted<T> {
    /// Wrap a secret value.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// The value itself, for the one place that must use it.
    pub const fn expose(&self) -> &T {
        &self.0
    }

    /// Unwrap the value.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> From<T> for Redacted<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl From<&str> for Redacted<String> {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

impl<T> fmt::Debug for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

impl<T> fmt::Display for Redacted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

#[cfg(test)]
mod tests {
    use super::Redacted;

    #[test]
    fn redacted_should_never_print_its_value() {
        let r = Redacted::new(String::from("hunter2-secret"));
        assert_eq!(
            (format!("{r:?}"), format!("{r}"), r.expose().as_str()),
            (
                "[redacted]".to_owned(),
                "[redacted]".to_owned(),
                "hunter2-secret"
            )
        );
    }
}
