pub mod entities;
pub mod entities_helper;
pub mod env;
pub mod routes;
pub mod serializers;
pub mod state;
pub mod utils;

use axum::{Router, middleware};
use tokio::net::TcpListener;
use tower_http::{catch_panic::CatchPanicLayer, compression::CompressionLayer};
use tracing_subscriber::EnvFilter;

use crate::{
    state::AppState,
    utils::{
        cors::cors_layer,
        middlewares::{
            panic::handle_panic, request_id::request_id_middleware,
            security_headers::security_headers_middleware,
        },
    },
};

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

pub async fn run() {
    init_tracing();

    let app_state: AppState = AppState::new().await;
    let router = Router::new()
        .merge(routes::health::health_check_router())
        .merge(routes::auth::auth_router())
        .merge(routes::users::users_router())
        .merge(routes::categories::category_router())
        .merge(routes::amenities::amenity_router())
        .merge(routes::blogs::blog_router())
        .merge(routes::retreats::retreat_router())
        .merge(routes::retreat_reviews::retreat_review_router())
        .merge(routes::gallery_categories::gallery_category_router())
        .merge(routes::retreat_galleries::retreat_gallery_router())
        .merge(routes::retreat_room_types::room_type_router())
        .merge(routes::retreat_packages::package_router())
        .merge(routes::wishlists::wishlist_router())
        .merge(routes::listing_requests::listing_request_router())
        .merge(routes::newsletter_subscribers::newsletter_subscriber_router())
        .layer(CompressionLayer::new())
        .layer(CatchPanicLayer::custom(handle_panic))
        .layer(cors_layer())
        .layer(middleware::from_fn(request_id_middleware))
        .layer(middleware::from_fn(security_headers_middleware))
        .with_state(app_state);

    let server_host = &env::ENV.server_host;
    let server_port = &env::ENV.server_port;
    let server_address: String = format!("{}:{}", server_host, server_port);

    let listener: TcpListener = TcpListener::bind(server_address).await.unwrap();
    axum::serve(listener, router).await.unwrap();
}
