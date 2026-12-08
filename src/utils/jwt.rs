use std::error::Error;

use jwt_simple::prelude::*;
use jwt_simple::{
    claims::{Claims, JWTClaims},
    prelude::{Duration, HS256Key},
    reexports::ct_codecs::{Decoder, Encoder, Hex},
};
use sha2::{Digest, Sha256};

use crate::{env, serializers::auth::TokenClaim};

/// A refresh token that has passed signature, expiry, and clock checks.
pub struct VerifiedRefreshToken {
    pub claim: TokenClaim,
    pub jwt_id: String,
}

/// Refresh tokens are stored as a SHA-256 hash of their `jti`. A database
/// leak therefore does not reveal a usable token, and lookups stay
/// deterministic.
pub fn hash_refresh_jti(jti: &str) -> String {
    let digest = Sha256::digest(jti.as_bytes());
    format!("{digest:x}")
}

#[allow(unused)]
pub async fn generate_jwt_key() -> String {
    let key: Vec<u8> = HS256Key::generate().to_bytes();
    // Each byte becomes 2 hex chars → 32 bytes = 64 chars
    let mut encoded_buf = [0u8; 64];
    // Perform encoding
    let encoded_str = Hex::encode_to_str(&mut encoded_buf, key).unwrap();
    encoded_str.to_string()
}

pub async fn get_jwt_key(key_str: &str) -> Vec<u8> {
    let mut encoded_buf = [0u8; 64];
    let key: Vec<u8> = Hex::decode(&mut encoded_buf, key_str.as_bytes(), None)
        .unwrap()
        .into();
    key
}

pub async fn get_access_jwt_key() -> HS256Key {
    let access_key: String = env::ENV.jwt_access_key.to_string();
    let byte_access_key: Vec<u8> = get_jwt_key(&access_key).await;
    let h256_access_key: HS256Key = HS256Key::from_bytes(&byte_access_key);
    h256_access_key
}

pub async fn get_refresh_jwt_key() -> HS256Key {
    let refresh_key: String = env::ENV.jwt_refresh_key.to_string();
    let byte_refresh_key: Vec<u8> = get_jwt_key(&refresh_key).await;
    let h256_refresh_key: HS256Key = HS256Key::from_bytes(&byte_refresh_key);
    h256_refresh_key
}

pub async fn generate_access_token(token_claim: TokenClaim) -> Result<String, Box<dyn Error>> {
    let h256_access_key: HS256Key = get_access_jwt_key().await;

    let access_claims: JWTClaims<TokenClaim> = Claims::with_custom_claims(
        token_claim,
        Duration::from_mins(env::ENV.jwt_access_lifetime_in_min),
    );
    let access_token: String = h256_access_key.authenticate(access_claims)?;
    Ok(access_token)
}

pub async fn generate_refresh_token(
    token_claim: TokenClaim,
    jwt_id: &str,
) -> Result<String, Box<dyn Error>> {
    let h256_refresh_key: HS256Key = get_refresh_jwt_key().await;

    let mut refresh_claims: JWTClaims<TokenClaim> = Claims::with_custom_claims(
        token_claim,
        Duration::from_mins(env::ENV.jwt_refresh_lifetime_in_min),
    );
    refresh_claims.jwt_id = Some(jwt_id.to_string());
    let refresh_token: String = h256_refresh_key.authenticate(refresh_claims)?;
    Ok(refresh_token)
}

fn verification_options(max_validity_in_min: u64) -> VerificationOptions {
    // Tokens must not be accepted before their `nbf`/`iat` time. A small
    // tolerance covers ordinary clock drift without letting a future-dated
    // token through. A token is rejected once it is older than the configured
    // lifetime.
    VerificationOptions {
        accept_future: false,
        time_tolerance: Some(Duration::from_secs(30)),
        max_validity: Some(Duration::from_mins(max_validity_in_min)),
        ..Default::default()
    }
}

pub async fn get_access_token_claim(access_token: &str) -> Result<TokenClaim, Box<dyn Error>> {
    let h256_access_key: HS256Key = get_access_jwt_key().await;
    let options = verification_options(env::ENV.jwt_access_lifetime_in_min);

    let claims: JWTClaims<TokenClaim> =
        h256_access_key.verify_token::<TokenClaim>(access_token, Some(options))?;
    Ok(claims.custom)
}

pub async fn get_refresh_token_claim(
    refresh_token: &str,
) -> Result<VerifiedRefreshToken, Box<dyn Error>> {
    let h256_refresh_key: HS256Key = get_refresh_jwt_key().await;
    let options = verification_options(env::ENV.jwt_refresh_lifetime_in_min);

    let claims: JWTClaims<TokenClaim> =
        h256_refresh_key.verify_token::<TokenClaim>(refresh_token, Some(options))?;

    // A refresh token without a `jti` was issued before sessions were tracked
    // and cannot be matched to a server-side session.
    let jwt_id: String = claims
        .jwt_id
        .clone()
        .ok_or_else(|| "Refresh token is missing an id".to_string())?;

    Ok(VerifiedRefreshToken {
        claim: claims.custom,
        jwt_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_options_reject_future_tokens_and_use_configured_lifetime() {
        let options = verification_options(10);
        assert!(!options.accept_future);
        assert_eq!(options.time_tolerance, Some(Duration::from_secs(30)));
        assert_eq!(options.max_validity, Some(Duration::from_mins(10)));
    }

    #[test]
    fn refresh_jti_hash_is_deterministic_and_not_reversible() {
        let jti = "6a58a2b0-5ab1-4f3e-9d5f-6a8330c7b1e6";
        let hash = hash_refresh_jti(jti);
        assert_eq!(hash, hash_refresh_jti(jti));
        assert_eq!(hash.len(), 64);
        assert!(!hash.contains(jti));
        assert_ne!(hash, hash_refresh_jti("another-jti"));
    }
}
