use crate::{entities_helper::RetreatReviewModel, utils::serializer::deserialize_some};
use serde::{Deserialize, Serialize};
use validator::Validate;

#[derive(Debug, Clone, Deserialize, Validate)]
pub struct CreateRetreatReviewSerializer {
    pub rating: f64,
    pub review: Option<String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct ReadRetreatReviewSerializer {
    review_id: i64,
    retreat_id: i64,
    user_id: i64,
    user_name: String,
    rating: f64,
    review: Option<String>,
}

impl ReadRetreatReviewSerializer {
    pub fn from_model(value: RetreatReviewModel, user_name: String) -> Self {
        Self {
            review_id: value.review_id,
            retreat_id: value.retreat_id,
            user_id: value.user_id,
            user_name,
            rating: value.rating,
            review: value.review,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Validate)]
pub struct UpdateRetreatReviewSerializer {
    pub rating: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_some")]
    pub review: Option<Option<String>>,
}
