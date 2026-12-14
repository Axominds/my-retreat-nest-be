use axum::{
    Json, Router,
    body::Body,
    extract::State,
    http::{Response, StatusCode},
    routing::post,
};
use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, IntoActiveModel, QueryFilter,
    sea_query::Expr,
};
use uuid::Uuid;
use validator::Validate;

use crate::{
    entities_helper::{
        AdminUserColumn, AdminUserEntity, PasswordResetTokenActiveModel, PasswordResetTokenColumn,
        PasswordResetTokenEntity, RefreshSessionActiveModel, RefreshSessionColumn,
        RefreshSessionEntity, RetreatUserColumn, RetreatUserEntity, UserColumn, UserEntity,
        UserModel,
    },
    env,
    serializers::auth::{
        ChangePasswordSerializer, ForgotPasswordSerializer, LoginResponseSerializer,
        LoginSerializer, LogoutSerializer, RefreshSerializer, ResetPasswordSerializer, TokenClaim,
    },
    state::AppState,
    utils::{
        extractors::auth::AuthUserOrAdmin,
        jwt::{
            generate_access_token, generate_refresh_token, get_refresh_token_claim,
            hash_refresh_jti,
        },
        password::{check_password, create_password},
        response::{CustomResponse, to_error_response, to_error_response_with_message},
    },
};

const INVALID_CREDENTIALS_MESSAGE: &str = "Invalid email or password.";
const INVALID_SESSION_MESSAGE: &str = "Invalid or expired session.";

/// Concurrent refreshes (for example two tabs restoring a session at the same
/// time) may present a token that was rotated a moment ago. Treat reuse within
/// this window as a benign race and rotate the family's active token instead
/// of revoking the family. Reuse after the window is treated as theft.
const REFRESH_REUSE_GRACE_SECONDS: i64 = 10;

/// A valid Argon2id hash used only to keep the unknown-email path as expensive
/// as the wrong-password path. The password itself is never accepted.
const DUMMY_PASSWORD_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$QkJCQkJCQkJCQkJCQkJCQg$eY9cFl6BRDg10C1B9RMs9L3tkidb/+B8Agyc1QALH5w";

fn invalid_credentials_response() -> Response<Body> {
    to_error_response_with_message(INVALID_CREDENTIALS_MESSAGE, StatusCode::UNAUTHORIZED)
}

fn invalid_session_response() -> Response<Body> {
    to_error_response_with_message(INVALID_SESSION_MESSAGE, StatusCode::UNAUTHORIZED)
}

fn refresh_session_expiry() -> DateTime<FixedOffset> {
    (Utc::now() + chrono::Duration::minutes(env::ENV.jwt_refresh_lifetime_in_min as i64)).into()
}

/// Issues a refresh token and records its `jti` hash as a session row.
async fn create_refresh_session(
    state: &AppState,
    token_claim: TokenClaim,
    family_id: Uuid,
) -> Result<String, Response<Body>> {
    let jwt_id: String = Uuid::new_v4().to_string();
    let refresh_token: String = generate_refresh_token(token_claim.clone(), &jwt_id)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let active_model = RefreshSessionActiveModel {
        id: Set(Uuid::new_v4()),
        user_id: Set(token_claim.user_id),
        login_type: Set(token_claim.login_type),
        token_hash: Set(hash_refresh_jti(&jwt_id)),
        family_id: Set(family_id),
        expires_at: Set(refresh_session_expiry()),
        revoked_at: Set(None),
        ..Default::default()
    };

    active_model
        .insert(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    Ok(refresh_token)
}

/// Atomically revokes a session only if it is still active. Returns `false`
/// when another request claimed it first.
async fn claim_refresh_session(state: &AppState, session_id: Uuid) -> Result<bool, Response<Body>> {
    let result = RefreshSessionEntity::update_many()
        .col_expr(RefreshSessionColumn::RevokedAt, Expr::current_timestamp())
        .col_expr(RefreshSessionColumn::RotatedAt, Expr::current_timestamp())
        .filter(RefreshSessionColumn::Id.eq(session_id))
        .filter(RefreshSessionColumn::RevokedAt.is_null())
        .exec(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    Ok(result.rows_affected == 1)
}

/// Revokes every still-active token in a session family. Used on replay,
/// logout, and password reset.
async fn revoke_refresh_family(state: &AppState, family_id: Uuid) -> Result<(), Response<Body>> {
    RefreshSessionEntity::update_many()
        .col_expr(RefreshSessionColumn::RevokedAt, Expr::current_timestamp())
        .filter(RefreshSessionColumn::FamilyId.eq(family_id))
        .filter(RefreshSessionColumn::RevokedAt.is_null())
        .exec(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    Ok(())
}

async fn revoke_all_user_sessions(state: &AppState, user_id: i64) -> Result<(), Response<Body>> {
    RefreshSessionEntity::update_many()
        .col_expr(RefreshSessionColumn::RevokedAt, Expr::current_timestamp())
        .filter(RefreshSessionColumn::UserId.eq(user_id))
        .filter(RefreshSessionColumn::RevokedAt.is_null())
        .exec(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    Ok(())
}

/// Re-checks that the account still has access to the portal it logged into.
async fn portal_access_exists(
    state: &AppState,
    user_id: i64,
    login_type: &str,
) -> Result<bool, Response<Body>> {
    match login_type {
        "normal" => Ok(true),
        "admin" => Ok(AdminUserEntity::find()
            .filter(AdminUserColumn::UserId.eq(user_id))
            .one(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
            .is_some()),
        "retreat" => Ok(RetreatUserEntity::find()
            .filter(RetreatUserColumn::UserId.eq(user_id))
            .one(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
            .is_some()),
        _ => Ok(false),
    }
}

async fn login(
    State(state): State<AppState>,
    Json(payload): Json<LoginSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    let instance: Option<UserModel> = UserEntity::find()
        .filter(UserColumn::Email.eq(payload.email))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let Some(instance) = instance else {
        // Keep the unknown-email path close to the wrong-password path so the
        // response time does not confirm whether the account exists.
        if let Err(error) = check_password(&payload.password, DUMMY_PASSWORD_HASH).await {
            tracing::error!(error = %error, "Dummy password verification failed");
        }
        return Err(invalid_credentials_response());
    };

    let password_matched: bool = check_password(&payload.password, &instance.password)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    if !password_matched {
        return Err(invalid_credentials_response());
    }

    match payload.login_type.as_str() {
        "normal" => {}
        "admin" => {
            AdminUserEntity::find()
                .filter(AdminUserColumn::UserId.eq(instance.user_id))
                .one(&state.database)
                .await
                .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
                .ok_or_else(|| {
                    to_error_response_with_message("Not an admin user.", StatusCode::FORBIDDEN)
                })?;
        }
        "retreat" => {
            RetreatUserEntity::find()
                .filter(RetreatUserColumn::UserId.eq(instance.user_id))
                .one(&state.database)
                .await
                .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
                .ok_or_else(|| {
                    to_error_response_with_message("Not a retreat user.", StatusCode::FORBIDDEN)
                })?;
        }
        _ => {
            return Err(to_error_response_with_message(
                "Invalid login type.",
                StatusCode::BAD_REQUEST,
            ));
        }
    }

    let token_claim: TokenClaim = TokenClaim {
        user_id: instance.user_id,
        name: instance.name,
        email: instance.email,
        login_type: payload.login_type,
    };

    let access_token: String = generate_access_token(token_claim.clone())
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let refresh_token: String = create_refresh_session(&state, token_claim, Uuid::new_v4()).await?;

    let serializer: LoginResponseSerializer = LoginResponseSerializer {
        access_token,
        refresh_token,
    };

    Ok(CustomResponse::<LoginResponseSerializer, ()>::builder(serializer).build())
}

async fn refresh(
    State(state): State<AppState>,
    Json(payload): Json<RefreshSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    let refresh_token: String = payload.refresh_token;

    let verified = get_refresh_token_claim(&refresh_token)
        .await
        .map_err(|_| invalid_session_response())?;
    let claims: TokenClaim = verified.claim;
    let token_hash: String = hash_refresh_jti(&verified.jwt_id);
    let now = Utc::now();

    let user_exists: bool = UserEntity::find()
        .filter(UserColumn::Email.eq(claims.email.clone()))
        .filter(UserColumn::UserId.eq(claims.user_id))
        .filter(UserColumn::Name.eq(claims.name.clone()))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .is_some();
    if !user_exists {
        return Err(invalid_session_response());
    }

    if !portal_access_exists(&state, claims.user_id, &claims.login_type).await? {
        return Err(invalid_session_response());
    }

    // Two attempts cover a benign concurrent refresh: if another request
    // rotated the token between our read and our conditional revoke, the
    // second pass takes the grace path.
    for _ in 0..2 {
        let session = RefreshSessionEntity::find()
            .filter(RefreshSessionColumn::TokenHash.eq(&token_hash))
            .one(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
        let Some(session) = session else {
            return Err(invalid_session_response());
        };

        if session.login_type != claims.login_type {
            return Err(invalid_session_response());
        }

        if let Some(revoked_at) = session.revoked_at {
            // Only a rotation may be replayed inside the grace window. A
            // logout or password reset sets `revoked_at` without
            // `rotated_at` and must always fail closed.
            if session.rotated_at.is_none() {
                return Err(invalid_session_response());
            }

            let reused_after_seconds = now.signed_duration_since(revoked_at).num_seconds();
            if !(0..=REFRESH_REUSE_GRACE_SECONDS).contains(&reused_after_seconds) {
                // Reuse outside the grace window means the token leaked.
                revoke_refresh_family(&state, session.family_id).await?;
                return Err(invalid_session_response());
            }

            // A concurrent refresh already rotated this token. Issue another
            // session in the same family without revoking the current active
            // token, so neither racing client is logged out.
            let refresh_token: String =
                create_refresh_session(&state, claims.clone(), session.family_id).await?;
            let access_token: String = generate_access_token(claims)
                .await
                .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
            let serializer = LoginResponseSerializer {
                access_token,
                refresh_token,
            };
            return Ok(CustomResponse::<LoginResponseSerializer, ()>::builder(serializer).build());
        }

        if session.expires_at <= now {
            let _ = claim_refresh_session(&state, session.id).await?;
            return Err(invalid_session_response());
        }

        let family_id = session.family_id;
        if !claim_refresh_session(&state, session.id).await? {
            continue;
        }

        let refresh_token: String =
            create_refresh_session(&state, claims.clone(), family_id).await?;
        let access_token: String = generate_access_token(claims)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

        let serializer: LoginResponseSerializer = LoginResponseSerializer {
            access_token,
            refresh_token,
        };

        return Ok(CustomResponse::<LoginResponseSerializer, ()>::builder(serializer).build());
    }

    Err(invalid_session_response())
}

async fn logout(
    State(state): State<AppState>,
    Json(payload): Json<LogoutSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    // Logout is best-effort: an invalid or already-expired token must not
    // produce an error that leaves the caller stuck signed in.
    let verified = get_refresh_token_claim(&payload.refresh_token)
        .await
        .map_err(|_| ())
        .ok();
    if let Some(verified) = verified {
        let token_hash: String = hash_refresh_jti(&verified.jwt_id);
        if let Some(session) = RefreshSessionEntity::find()
            .filter(RefreshSessionColumn::TokenHash.eq(token_hash))
            .one(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        {
            revoke_refresh_family(&state, session.family_id).await?;
        }
    }

    Ok(CustomResponse::<(), ()>::builder(())
        .message("Logged out successfully.")
        .status_code(StatusCode::OK)
        .build())
}

async fn forgot_password(
    State(state): State<AppState>,
    Json(payload): Json<ForgotPasswordSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    // Always return success to avoid user enumeration
    let user = UserEntity::find()
        .filter(UserColumn::Email.eq(&payload.email))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    if let Some(user) = user {
        let token = Uuid::new_v4().to_string();
        let expires_at = Utc::now() + chrono::Duration::hours(1);

        let active_model = PasswordResetTokenActiveModel {
            id: Set(Uuid::new_v4()),
            user_id: Set(user.user_id),
            token: Set(token.clone()),
            expires_at: Set(expires_at.into()),
            used_at: Set(None),
            created_at: Set(Utc::now().into()),
        };

        active_model
            .insert(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

        let mailer = state.mailer.clone();
        let email = payload.email.clone();
        tokio::spawn(async move {
            mailer.send_reset_email(&email, &token).await;
        });
    }

    Ok(CustomResponse::<(), ()>::builder({})
        .message("If an account with that email exists, a password reset link has been sent.")
        .status_code(StatusCode::OK)
        .build())
}

async fn reset_password(
    State(state): State<AppState>,
    Json(payload): Json<ResetPasswordSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    let now: chrono::DateTime<FixedOffset> = Utc::now().into();

    let token_record = PasswordResetTokenEntity::find()
        .filter(PasswordResetTokenColumn::Token.eq(&payload.token))
        .filter(PasswordResetTokenColumn::UsedAt.is_null())
        .filter(PasswordResetTokenColumn::ExpiresAt.gt(now.clone()))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message(
                "Invalid or expired reset token.",
                StatusCode::BAD_REQUEST,
            )
        })?;

    let hashed_password = create_password(&payload.new_password)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let user = UserEntity::find()
        .filter(UserColumn::UserId.eq(token_record.user_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| to_error_response_with_message("User not found.", StatusCode::NOT_FOUND))?;

    let user_id: i64 = user.user_id;
    let mut user_active_model = user.into_active_model();
    user_active_model.password = Set(hashed_password);
    user_active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    // A password reset invalidates every existing session, including other
    // devices and other portals.
    revoke_all_user_sessions(&state, user_id).await?;

    let mut token_active_model = token_record.into_active_model();
    token_active_model.used_at = Set(Some(now.into()));
    token_active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    Ok(CustomResponse::<(), ()>::builder({})
        .message("Password has been reset successfully.")
        .status_code(StatusCode::OK)
        .build())
}

async fn change_password(
    State(state): State<AppState>,
    AuthUserOrAdmin(auth): AuthUserOrAdmin,
    Json(payload): Json<ChangePasswordSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    let user = auth.user().clone();
    let user_id: i64 = user.user_id;

    let current_matched: bool = check_password(&payload.current_password, &user.password)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    if !current_matched {
        // 400 (not 401) so the frontend does not attempt a silent token refresh
        // and retry a request that will always fail on the same password.
        return Err(to_error_response_with_message(
            "Current password is incorrect.",
            StatusCode::BAD_REQUEST,
        ));
    }

    let same_as_current: bool = check_password(&payload.new_password, &user.password)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    if same_as_current {
        return Err(to_error_response_with_message(
            "New password must be different from the current password.",
            StatusCode::BAD_REQUEST,
        ));
    }

    let hashed_password: String = create_password(&payload.new_password)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let mut user_active_model = user.into_active_model();
    user_active_model.password = Set(hashed_password);
    user_active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    // A password change invalidates every existing session, including other
    // devices and other portals. The client signs out and re-authenticates.
    revoke_all_user_sessions(&state, user_id).await?;

    Ok(CustomResponse::<(), ()>::builder(())
        .message("Password changed successfully. Please sign in again.")
        .status_code(StatusCode::OK)
        .build())
}

pub fn auth_router() -> Router<AppState> {
    let router = Router::new()
        .route("/auth/login/", post(login))
        .route("/auth/refresh/", post(refresh))
        .route("/auth/logout/", post(logout))
        .route("/auth/forgot-password/", post(forgot_password))
        .route("/auth/reset-password/", post(reset_password))
        .route("/auth/change-password/", post(change_password));
    return router;
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    #[tokio::test]
    async fn dummy_password_hash_is_valid_argon2() {
        assert!(
            check_password("not-the-dummy-password", DUMMY_PASSWORD_HASH)
                .await
                .is_ok()
        );
        assert!(
            !check_password("not-the-dummy-password", DUMMY_PASSWORD_HASH)
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn invalid_credentials_response_is_generic_and_unauthorized() {
        let response = invalid_credentials_response();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(body.contains(INVALID_CREDENTIALS_MESSAGE));
        assert!(!body.contains("User not found"));
        assert!(!body.contains("Invalid Password"));
    }
}
