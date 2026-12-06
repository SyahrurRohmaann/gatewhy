use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use zeroize::Zeroize;

/// A secret string whose plaintext is protected structurally (ADR-0006):
///
/// - `Debug` prints `[REDACTED]`, so `{:?}` over config/key state can never
///   leak a plaintext key or prompt into logs.
/// - `Drop` overwrites the buffer before freeing it (best effort).
/// - Plaintext is reachable only through the explicit [`SecretString::expose`]
///   call at the single point that needs it (building an `Authorization`
///   header, verifying a bearer token, inserting the operator prompt).
///
/// `Serialize` is intentionally NOT derived the same way `Deserialize` is:
/// if this type is ever serialized it must not emit the plaintext. For now
/// configs are only deserialized from TOML, never serialized back.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SecretString {
    inner: String,
}

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        SecretString {
            inner: value.into(),
        }
    }

    /// The one deliberate way to read the plaintext. Callers must use the
    /// value immediately (header construction, comparison) and never log it.
    pub fn expose(&self) -> &str {
        &self.inner
    }

    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    pub fn trim_is_empty(&self) -> bool {
        self.inner.trim().is_empty()
    }

    pub fn len(&self) -> usize {
        self.inner.len()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        // Overwrite before the allocation is freed (`zeroize` uses volatile
        // writes internally so the compiler cannot elide them). This stays
        // best-effort: copies the compiler made elsewhere are out of reach.
        self.inner.zeroize();
    }
}

impl<'de> Deserialize<'de> for SecretString {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Ok(SecretString::new(s))
    }
}

impl Serialize for SecretString {
    fn serialize<S>(&self, _serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        // Never emit plaintext during serialization. Configs are never
        // serialized back to disk today; refusing keeps that invariant
        // structural instead of conventional.
        Err(serde::ser::Error::custom(
            "SecretString must not be serialized",
        ))
    }
}

impl From<String> for SecretString {
    fn from(value: String) -> Self {
        SecretString::new(value)
    }
}

impl Default for SecretString {
    fn default() -> Self {
        SecretString::new("")
    }
}

impl From<&str> for SecretString {
    fn from(value: &str) -> Self {
        SecretString::new(value)
    }
}

impl fmt::Display for SecretString {
    /// Display is for the single deliberate emission point (an upstream
    /// `Authorization: Bearer …` header). `format!("{}", secret)` produces
    /// the plaintext — callers must not log Display output.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_redacted() {
        let s = SecretString::new("sk-super-secret-value");
        let dbg = format!("{:?}", s);
        assert_eq!(dbg, "[REDACTED]");
        assert!(!dbg.contains("super-secret"));
        // Derived Debug over a struct holding one is redacted too.
        #[derive(Debug)]
        #[allow(dead_code)]
        struct Holder {
            k: SecretString,
        }
        let h = Holder { k: s };
        assert!(!format!("{:?}", h).contains("super-secret"));
    }

    #[test]
    fn expose_and_len_work() {
        let s = SecretString::new("abc");
        assert_eq!(s.expose(), "abc");
        assert_eq!(s.len(), 3);
        assert!(!s.is_empty());
        assert!(SecretString::new("   ").trim_is_empty());
    }

    #[test]
    fn deserialize_from_toml_string() {
        #[derive(Deserialize)]
        struct Holder {
            k: SecretString,
        }
        let h: Holder = toml::from_str("k = \"hello\"").unwrap();
        assert_eq!(h.k.expose(), "hello");
    }

    #[test]
    fn serialize_refuses_plaintext() {
        let s = SecretString::new("sk-nope");
        let err = toml::to_string(&s);
        assert!(err.is_err());
    }
}
