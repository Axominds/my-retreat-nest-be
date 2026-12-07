use axum::{body::Body, http::StatusCode, response::Response};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter};

use crate::{
    entities_helper::{RetreatColumn, RetreatEntity, RetreatUserColumn, RetreatUserEntity},
    utils::{extractors::auth::AuthPrincipal, response::to_error_response_with_message},
};

/// Allows published retreats for everyone. Unpublished retreats are visible only
/// to global admins and staff with a `retreat_users` row for that retreat.
///
/// Both "missing" and "not allowed" return the same `404` so drafts do not leak
/// their existence.
pub async fn ensure_retreat_readable(
    db: &DatabaseConnection,
    principal: Option<&AuthPrincipal>,
    retreat_id: i64,
) -> Result<(), Response<Body>> {
    let retreat = RetreatEntity::find()
        .filter(RetreatColumn::RetreatId.eq(retreat_id))
        .one(db)
        .await
        .map_err(|e| {
            crate::utils::response::to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR)
        })?;

    let Some(retreat) = retreat else {
        return Err(not_found());
    };
    if retreat.is_published {
        return Ok(());
    }

    match principal {
        Some(AuthPrincipal::Admin(_)) => Ok(()),
        Some(AuthPrincipal::Retreat(user)) => {
            let membership = RetreatUserEntity::find()
                .filter(RetreatUserColumn::UserId.eq(user.user_id))
                .filter(RetreatUserColumn::RetreatId.eq(retreat_id))
                .one(db)
                .await
                .map_err(|e| {
                    crate::utils::response::to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR)
                })?;
            if membership.is_some() {
                Ok(())
            } else {
                Err(not_found())
            }
        }
        _ => Err(not_found()),
    }
}

fn not_found() -> Response<Body> {
    to_error_response_with_message("Retreat not found.", StatusCode::NOT_FOUND)
}
