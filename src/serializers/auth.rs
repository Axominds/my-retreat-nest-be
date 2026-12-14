use serde::{Deserialize, Serialize};
use validator::Validate;

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct LoginSerializer {
    pub email: String,
    pub password: String,
    pub login_type: String,
}

#[derive(Debug, Serialize, Clone)]
pub struct LoginResponseSerializer {
    pub access_token: String,
    pub refresh_token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenClaim {
    pub user_id: i64,
    pub email: String,
    pub name: String,
    pub login_type: String,
}

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct RefreshSerializer {
    pub refresh_token: String,
}

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct ForgotPasswordSerializer {
    #[validate(email)]
    pub email: String,
}

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct ResetPasswordSerializer {
    pub token: String,
    #[validate(custom(function = "crate::utils::validation::validate_password"))]
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct ChangePasswordSerializer {
    pub current_password: String,
    #[validate(custom(function = "crate::utils::validation::validate_password"))]
    pub new_password: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use validator::Validate;

    #[test]
    fn change_password_enforces_the_password_policy() {
        let short = ChangePasswordSerializer {
            current_password: "current-password".to_string(),
            new_password: "too-short".to_string(),
        };
        assert!(short.validate().is_err());

        let valid = ChangePasswordSerializer {
            current_password: "current-password".to_string(),
            new_password: "correct horse battery staple".to_string(),
        };
        assert!(valid.validate().is_ok());
    }
}

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct LogoutSerializer {
    pub refresh_token: String,
}
