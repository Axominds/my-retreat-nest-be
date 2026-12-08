pub use sea_orm_migration::prelude::*;

mod m20220101_000001_create_users;
mod m20250914_055232_updated_at_trigger;
mod m20250914_055447_add_updated_at_trigger_in_users;
mod m20251008_141025_retreat_and_retreat_users;
mod m20251030_145305_user_wishlist;
mod m20251030_150713_retreat_reviews;
mod m20251103_162943_retreat_gallery;
mod m20251109_154739_gallery_category;
mod m20260727_password_reset_tokens;
mod m20260728_create_admin_users;
mod m20260718_gallery_category_non_nullable;
mod m20260718_retreat_category_images;
mod m20260729_add_retreat_id_to_gallery_categories;
mod m20260730_make_retreat_fields_required;
mod m20260729_add_is_featured_to_retreats;
mod m20260731_create_listing_requests;
mod m20260831_create_amenities;
mod m20260906_create_newsletter_subscribers;
mod m20260907_add_user_id_to_newsletter_subscribers;
mod m20260926_create_blogs;
mod m20260927_create_retreat_offerings;
mod m20260929_120000_add_story_to_retreats;
mod m20261207_000001_create_refresh_sessions;
mod m20261208_000001_add_rotated_at_to_refresh_sessions;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20220101_000001_create_users::Migration),
            Box::new(m20250914_055232_updated_at_trigger::Migration),
            Box::new(m20250914_055447_add_updated_at_trigger_in_users::Migration),
            Box::new(m20251008_141025_retreat_and_retreat_users::Migration),
            Box::new(m20251030_145305_user_wishlist::Migration),
            Box::new(m20251030_150713_retreat_reviews::Migration),
            Box::new(m20251103_162943_retreat_gallery::Migration),
            Box::new(m20251109_154739_gallery_category::Migration),
            Box::new(m20260727_password_reset_tokens::Migration),
            Box::new(m20260728_create_admin_users::Migration),
            Box::new(m20260718_gallery_category_non_nullable::Migration),
            Box::new(m20260718_retreat_category_images::Migration),
            Box::new(m20260729_add_retreat_id_to_gallery_categories::Migration),
            Box::new(m20260730_make_retreat_fields_required::Migration),
            Box::new(m20260729_add_is_featured_to_retreats::Migration),
            Box::new(m20260731_create_listing_requests::Migration),
            Box::new(m20260831_create_amenities::Migration),
            Box::new(m20260906_create_newsletter_subscribers::Migration),
            Box::new(m20260907_add_user_id_to_newsletter_subscribers::Migration),
            Box::new(m20260926_create_blogs::Migration),
            Box::new(m20260927_create_retreat_offerings::Migration),
            Box::new(m20260929_120000_add_story_to_retreats::Migration),
            Box::new(m20261207_000001_create_refresh_sessions::Migration),
            Box::new(m20261208_000001_add_rotated_at_to_refresh_sessions::Migration),
        ]
    }
}
