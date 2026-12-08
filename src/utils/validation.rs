use std::borrow::Cow;

use validator::ValidationError;

/// ASVS 5.0 L2 (5.2.1/5.2.2): passwords must allow at least 64 characters and
/// must be at least 12 characters long. Composition rules are intentionally
/// not enforced; length and an upper bound are the only requirements.
pub const MIN_PASSWORD_LENGTH: usize = 12;
pub const MAX_PASSWORD_LENGTH: usize = 128;

pub fn validate_password(password: &str) -> Result<(), ValidationError> {
    let length = password.chars().count();
    if length < MIN_PASSWORD_LENGTH {
        return Err(
            ValidationError::new("password_too_short").with_message(Cow::from(format!(
                "Password must be at least {MIN_PASSWORD_LENGTH} characters long."
            ))),
        );
    }
    if length > MAX_PASSWORD_LENGTH {
        return Err(
            ValidationError::new("password_too_long").with_message(Cow::from(format!(
                "Password must be at most {MAX_PASSWORD_LENGTH} characters long."
            ))),
        );
    }
    if password.trim().is_empty() {
        return Err(ValidationError::new("password_blank")
            .with_message(Cow::from("Password must not be blank.")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_short_passwords() {
        assert!(validate_password("short").is_err());
        assert!(validate_password("11-characte").is_err());
    }

    #[test]
    fn accepts_long_passphrases_without_composition_rules() {
        assert!(validate_password("correct horse battery staple").is_ok());
        assert!(validate_password("alllowercaseletters").is_ok());
        assert!(validate_password("हाम्रो साझा गोप्य वाक्यांश").is_ok());
    }

    #[test]
    fn rejects_oversized_and_blank_passwords() {
        assert!(validate_password(&"a".repeat(MAX_PASSWORD_LENGTH + 1)).is_err());
        assert!(validate_password(&" ".repeat(MIN_PASSWORD_LENGTH + 1)).is_err());
    }
}
