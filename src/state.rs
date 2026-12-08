use std::sync::Arc;

use sea_orm::Database;

use crate::{env, utils::mail::Mailer};

/// Cloned by axum for every request, so every field must be cheap to clone.
/// `Arc<Mailer>` keeps the SMTP/TLS setup (which loads the system CA store)
/// to one call at startup instead of once per request.
#[derive(Clone, Debug)]
pub struct AppState {
    pub database: sea_orm::DatabaseConnection,
    pub mailer: Arc<Mailer>,
}

impl AppState {
    pub async fn new() -> Self {
        Self {
            database: Database::connect(&env::ENV.database_url).await.unwrap(),
            mailer: Arc::new(Mailer::new()),
        }
    }
}
