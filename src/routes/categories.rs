use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{Response, StatusCode},
    routing::{delete, get, patch, post},
};
use sea_orm::sea_query::{Expr, extension::postgres::PgExpr};
use sea_orm::{
    ActiveModelTrait, ActiveValue::Set, ColumnTrait, EntityTrait, IntoActiveModel, PaginatorTrait,
    QueryFilter, QuerySelect, TryIntoModel,
};
use validator::Validate;

use crate::{
    entities_helper::{CategoryActiveModel, CategoryColumn, CategoryEntity, CategoryModel},
    serializers::{
        categories::{
            CategoryFilter, CreateCategorySerializer, ReadCategorySerializer,
            UpdateCategorySerializer,
        },
        pagination::{Paginate, PaginationMeta},
    },
    set_active_model_fields, set_fields,
    state::AppState,
    utils::{
        extractors::auth::AuthAdmin,
        response::{CustomResponse, to_error_response, to_error_response_with_message},
        storage::{self, read_image_with_headers},
        uploads::{MAX_UPLOAD_REQUEST_BYTES, read_image_field, upload_error_response},
    },
};

async fn create_category(
    State(state): State<AppState>,
    AuthAdmin(_): AuthAdmin,
    Json(payload): Json<CreateCategorySerializer>,
) -> Result<Response<Body>, Response<Body>> {
    println!("{:?}", payload);
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;
    let active_model: CategoryActiveModel = set_active_model_fields!(payload, CategoryActiveModel, {
        name,
        description
    });
    // save category
    let active_model: CategoryActiveModel = active_model
        .save(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;
    // convert to ReadCategorySerializer serializer
    let serializer: ReadCategorySerializer = active_model
        .try_into_model()
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .into();
    Ok(
        CustomResponse::<ReadCategorySerializer, ()>::builder(serializer)
            .message("Category created successfully.")
            .status_code(StatusCode::CREATED)
            .build(),
    )
}

async fn list_categories(
    State(state): State<AppState>,
    Query(filter): Query<CategoryFilter>,
) -> Result<Response<Body>, Response<Body>> {
    let mut query = CategoryEntity::find();

    if let Some(ref search) = filter.search {
        query = query.filter(Expr::col(CategoryColumn::Name).ilike(format!("%{}%", search)));
    }

    let total: u64 = query.clone().count(&state.database).await.unwrap();

    let instances: Vec<CategoryModel> = query
        .clone()
        .limit(filter.limit())
        .offset(filter.offset())
        .all(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let serializers: Vec<ReadCategorySerializer> =
        instances.into_iter().map(|model| model.into()).collect();

    let pagination_meta = filter.build_meta(total);
    Ok(
        CustomResponse::<Vec<ReadCategorySerializer>, PaginationMeta>::builder(serializers)
            .meta(pagination_meta)
            .build(),
    )
}

async fn get_category(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
) -> Result<Response<Body>, Response<Body>> {
    // Query a single record
    let instance = CategoryEntity::find()
        .filter(CategoryColumn::CategoryId.eq(category_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Category not found.", StatusCode::NOT_FOUND)
        })?;

    // Convert model to serializer
    let serializer: ReadCategorySerializer = instance.into();
    Ok(CustomResponse::<ReadCategorySerializer, ()>::builder(serializer).build())
}

async fn update_category(
    State(state): State<AppState>,
    AuthAdmin(_): AuthAdmin,
    Path(category_id): Path<i64>,
    Json(payload): Json<UpdateCategorySerializer>,
) -> Result<Response<Body>, Response<Body>> {
    payload
        .validate()
        .map_err(|e| to_error_response(e, StatusCode::BAD_REQUEST))?;
    // Find existing category
    let instance = CategoryEntity::find()
        .filter(CategoryColumn::CategoryId.eq(category_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Category not found.", StatusCode::NOT_FOUND)
        })?;

    // Convert to ActiveModel for editing
    let mut active_model: CategoryActiveModel = instance.into_active_model();

    set_fields!(active_model, payload, name, description);

    // Save the updated category
    let instance = active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    // Convert to serializer
    let serializer: ReadCategorySerializer = instance.into();

    // Return success
    Ok(
        CustomResponse::<ReadCategorySerializer, ()>::builder(serializer)
            .message("Category updated successfully.")
            .status_code(StatusCode::OK)
            .build(),
    )
}

async fn delete_category(
    State(state): State<AppState>,
    AuthAdmin(_): AuthAdmin,
    Path(category_id): Path<i64>,
) -> Result<Response<Body>, Response<Body>> {
    // Query a single record
    let instance = CategoryEntity::find()
        .filter(CategoryColumn::CategoryId.eq(category_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Category not found.", StatusCode::NOT_FOUND)
        })?;

    // Convert to ActiveModel for editing
    let active_model: CategoryActiveModel = instance.into_active_model();

    active_model
        .delete(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    // Convert model to serializer
    Ok(CustomResponse::<(), ()>::builder({})
        .message("Category deleted successfully.")
        .status_code(StatusCode::NO_CONTENT)
        .build())
}

async fn upload_category_thumbnail(
    State(state): State<AppState>,
    AuthAdmin(_): AuthAdmin,
    Path(category_id): Path<i64>,
    mut multipart: Multipart,
) -> Result<Response<Body>, Response<Body>> {
    let instance = CategoryEntity::find()
        .filter(CategoryColumn::CategoryId.eq(category_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Category not found.", StatusCode::NOT_FOUND)
        })?;

    let mut image_path: Option<String> = None;
    while let Some(field) = multipart.next_field().await.map_err(|_| {
        to_error_response_with_message("Failed to read uploaded file.", StatusCode::BAD_REQUEST)
    })? {
        if field.name() == Some("image") {
            let image = read_image_field(field)
                .await
                .map_err(upload_error_response)?;
            image_path = Some(
                storage::store_image(
                    image,
                    "category/thumbnail",
                    instance.thumbnail_image.clone(),
                )
                .await
                .map_err(upload_error_response)?,
            );
        }
    }

    let image_path = image_path.ok_or_else(|| {
        to_error_response_with_message("Image file is required.", StatusCode::BAD_REQUEST)
    })?;

    let mut active_model: CategoryActiveModel = instance.into_active_model();
    active_model.thumbnail_image = Set(Some(image_path));

    let instance = active_model
        .update(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let serializer: ReadCategorySerializer = instance.into();
    Ok(
        CustomResponse::<ReadCategorySerializer, ()>::builder(serializer)
            .message("Thumbnail uploaded successfully.")
            .build(),
    )
}

async fn get_category_thumbnail_image(
    State(state): State<AppState>,
    Path(category_id): Path<i64>,
) -> Result<Response<Body>, Response<Body>> {
    let instance = CategoryEntity::find()
        .filter(CategoryColumn::CategoryId.eq(category_id))
        .one(&state.database)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?
        .ok_or_else(|| {
            to_error_response_with_message("Category not found.", StatusCode::NOT_FOUND)
        })?;

    let image_path = instance.thumbnail_image.ok_or_else(|| {
        to_error_response_with_message("Thumbnail not found.", StatusCode::NOT_FOUND)
    })?;

    let (bytes, headers) = read_image_with_headers(image_path)
        .await
        .map_err(|e| to_error_response(e, StatusCode::INTERNAL_SERVER_ERROR))?;

    let mut builder = Response::builder().status(StatusCode::OK);
    for (key, value) in headers.iter() {
        builder = builder.header(key, value);
    }
    Ok(builder.body(Body::from(bytes)).unwrap())
}

pub fn category_router() -> Router<AppState> {
    let router = Router::new()
        .route("/categories/", post(create_category))
        .route("/categories/", get(list_categories))
        .route("/categories/{category_id}/", get(get_category))
        .route("/categories/{category_id}/", patch(update_category))
        .route("/categories/{category_id}/", delete(delete_category))
        .route(
            "/categories/{category_id}/thumbnail/",
            post(upload_category_thumbnail).layer(DefaultBodyLimit::max(MAX_UPLOAD_REQUEST_BYTES)),
        )
        .route(
            "/categories/{category_id}/thumbnail/image/",
            get(get_category_thumbnail_image),
        );
    return router;
}
