use password_worker::{Argon2idConfig, PasswordWorker};

const MAX_THREADS: usize = 8;

/// Argon2id parameters follow the OWASP Password Storage Cheat Sheet
/// baseline: m=19456 KiB (19 MiB), t=2, p=1, 32-byte output.
const TIME_COST: u32 = 2;
const MEM_COST: u32 = 19_456;
const HASH_LENGTH: u32 = 32;
const SALT_LENGTH: usize = 16;

fn hash_config() -> Argon2idConfig {
    // A fresh random salt is generated for every password. The salt is
    // embedded in the encoded hash, so verification needs no extra state.
    Argon2idConfig {
        salt: rand::random::<[u8; SALT_LENGTH]>().to_vec(),
        time_cost: TIME_COST,
        mem_cost: MEM_COST,
        hash_length: HASH_LENGTH,
    }
}

pub async fn create_password(password: &str) -> Result<String, Box<dyn std::error::Error>> {
    let password_worker = PasswordWorker::new_argon2id(MAX_THREADS)?;
    let hashed_password = password_worker.hash(password, hash_config()).await?;
    Ok(hashed_password)
}

pub async fn check_password(
    password: &str,
    hashed_password: &str,
) -> Result<bool, Box<dyn std::error::Error>> {
    let password_worker = PasswordWorker::new_argon2id(MAX_THREADS)?;
    let is_valid: bool = password_worker.verify(password, hashed_password).await?;
    Ok(is_valid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn same_password_hashes_differently() {
        let first = create_password("correct horse battery staple")
            .await
            .expect("hashing should succeed");
        let second = create_password("correct horse battery staple")
            .await
            .expect("hashing should succeed");

        assert_ne!(first, second, "each hash must use a unique salt");
    }

    #[tokio::test]
    async fn both_hashes_verify() {
        let first = create_password("s3cret-passphrase")
            .await
            .expect("hashing should succeed");
        let second = create_password("s3cret-passphrase")
            .await
            .expect("hashing should succeed");

        assert!(check_password("s3cret-passphrase", &first).await.unwrap());
        assert!(check_password("s3cret-passphrase", &second).await.unwrap());
        assert!(!check_password("wrong-password", &first).await.unwrap());
    }

    #[tokio::test]
    async fn encoded_hash_uses_owasp_parameters() {
        let hash = create_password("parameter-check")
            .await
            .expect("hashing should succeed");

        assert!(
            hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "unexpected Argon2id parameters: {hash}"
        );
    }
}
