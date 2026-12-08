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
pub struct LogoutSerializer {
    pub refresh_token: String,
}
