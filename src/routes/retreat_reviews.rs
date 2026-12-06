use std::collections::HashMap;

use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
    routing::{delete, get, patch, post},
};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QuerySelect, TryIntoModel,
};
use validator::Validate;

use crate::{
    entities_helper::{
        RetreatColumn, RetreatEntity, RetreatReviewActiveModel, RetreatReviewColumn,
        RetreatReviewEntity, RetreatReviewModel, UserColumn, UserEntity, UserModel,
    },
    serializers::{
        pagination::{Paginate, Pagination, PaginationMeta},
        retreat_reviews::{
            CreateRetreatReviewSerializer, ReadRetreatReviewSerializer,
            UpdateRetreatReviewSerializer,
        },
    },
    set_fields,
    state::AppState,
    utils::{
        extractors::auth::AuthUser,
        response::{CustomResponse, to_error_response, to_error_response_with_message},
    },
};

async fn create_retreat_review(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path(retreat_id): Path<i64>,
    Json(payload): Json<CreateRetreatReviewSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;
    // Find existing Retreat
    RetreatEntity::find()
        .filter(RetreatColumn::RetreatId.eq(retreat_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Retreat not found.", StatusCode::NOT_FOUND)
        })?;

    let active_model: RetreatReviewActiveModel = RetreatReviewActiveModel {
        rating: Set(payload.rating),
        review: Set(payload.review),
        user_id: Set(user.user_id),
        retreat_id: Set(retreat_id),
        ..Default::default()
    };

    // save user
    let active_model: RetreatReviewActiveModel = active_model
        .save(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let model: RetreatReviewModel = active_model
        .try_into_model()
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    let serializer: ReadRetreatReviewSerializer =
        ReadRetreatReviewSerializer::from_model(model, user.name);

    Ok(CustomResponse::<ReadRetreatReviewSerializer, ()>::builder(serializer).build())
}

async fn list_retreat_review(
    State(state): State<AppState>,
    Path(retreat_id): Path<i64>,
    Query(pagination): Query<Pagination>,
) -> Result<Response<Body>, Response<Body>> {
    // Find existing Retreat
    RetreatEntity::find()
        .filter(RetreatColumn::RetreatId.eq(retreat_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Retreat not found.", StatusCode::NOT_FOUND)
        })?;

    let page_size: u64 = pagination.limit();
    let instances: Vec<RetreatReviewModel> = RetreatReviewEntity::find()
        .filter(RetreatReviewColumn::RetreatId.eq(retreat_id))
        .limit(page_size)
        .offset(pagination.offset())
        .all(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let user_ids: Vec<i64> = instances.iter().map(|model| model.user_id).collect();
    let users: Vec<UserModel> = if user_ids.is_empty() {
        Vec::new()
    } else {
        UserEntity::find()
            .filter(UserColumn::UserId.is_in(user_ids))
            .all(&state.database)
            .await
            .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
    };
    let user_names: HashMap<i64, String> = users
        .into_iter()
        .map(|user| (user.user_id, user.name))
        .collect();

    let serializers: Vec<ReadRetreatReviewSerializer> = instances
        .into_iter()
        .map(|model| {
            let user_name = user_names
                .get(&model.user_id)
                .cloned()
                .unwrap_or_else(|| "Unknown user".to_string());
            ReadRetreatReviewSerializer::from_model(model, user_name)
        })
        .collect();

    let total: u64 = RetreatReviewEntity::find()
        .filter(RetreatReviewColumn::RetreatId.eq(retreat_id))
        .count(&state.database)
        .await
        .unwrap();
    let page: u64 = pagination.page();
    let total_pages: u64 = (total + page_size - 1) / page_size;
    let pagination_meta: PaginationMeta =
        PaginationMeta::build(total, total_pages, page_size, page);
    Ok(
        CustomResponse::<Vec<ReadRetreatReviewSerializer>, PaginationMeta>::builder(serializers)
            .meta(pagination_meta)
            .build(),
    )
}

async fn update_retreat_review(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path((retreat_id, review_id)): Path<(i64, i64)>,
    Json(payload): Json<UpdateRetreatReviewSerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;

    RetreatEntity::find()
        .filter(RetreatColumn::RetreatId.eq(retreat_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Retreat not found.", StatusCode::NOT_FOUND)
        })?;

    let instance: RetreatReviewModel = RetreatReviewEntity::find()
        .filter(RetreatReviewColumn::ReviewId.eq(review_id))
        .filter(RetreatReviewColumn::RetreatId.eq(retreat_id))
        .filter(RetreatReviewColumn::UserId.eq(user.user_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Retreat review not found.", StatusCode::NOT_FOUND)
        })?;

    // Convert to ActiveModel for editing
    let mut active_model: RetreatReviewActiveModel = instance.into_active_model();

    set_fields!(active_model, payload, rating, review);

    // Save the updated Retreat
    let instance = active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let serializer: ReadRetreatReviewSerializer =
        ReadRetreatReviewSerializer::from_model(instance, user.name);

    Ok(CustomResponse::<ReadRetreatReviewSerializer, ()>::builder(serializer).build())
}

async fn delete_retreat_review(
    State(state): State<AppState>,
    AuthUser(user): AuthUser,
    Path((retreat_id, review_id)): Path<(i64, i64)>,
) -> Result<Response<Body>, Response<Body>> {
    let instance: RetreatReviewModel = RetreatReviewEntity::find()
        .filter(RetreatReviewColumn::ReviewId.eq(review_id))
        .filter(RetreatReviewColumn::RetreatId.eq(retreat_id))
        .filter(RetreatReviewColumn::UserId.eq(user.user_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Retreat review not found.", StatusCode::NOT_FOUND)
        })?;

    // Convert to ActiveModel for editing
    let active_model: RetreatReviewActiveModel = instance.into_active_model();

    active_model
        .delete(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    // Convert model to serializer
    Ok(CustomResponse::<(), ()>::builder({})
        .message("Retreat review deleted successfully.")
        .status_code(StatusCode::NO_CONTENT)
        .build())
}

pub fn retreat_review_router() -> Router<AppState> {
    let router = Router::new()
        .route(
            "/retreats/{retreat_id}/reviews/",
            post(create_retreat_review),
        )
        .route("/retreats/{retreat_id}/reviews/", get(list_retreat_review))
        .route(
            "/retreats/{retreat_id}/reviews/{review_id}/",
            patch(update_retreat_review),
        )
        .route(
            "/retreats/{retreat_id}/reviews/{review_id}/",
            delete(delete_retreat_review),
        );
    return router;
}
