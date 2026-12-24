use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn generate_token() -> String {
    let mut hasher = Sha256::new();
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        hasher.update(now.as_nanos().to_le_bytes());
    }
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    let digest = hasher.finalize();
    format!("{digest:x}")
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    format!("{digest:x}", digest = hasher.finalize())
}

pub fn verify_token(token: &str, hash: &str) -> bool {
    let trimmed = token.trim();
    !trimmed.is_empty() && hash_token(trimmed) == hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_round_trip_hash() {
        let token = generate_token();
        assert_eq!(token.len(), 64);
        let hash = hash_token(&token);
        assert!(verify_token(&token, &hash));
        assert!(!verify_token("wrong", &hash));
    }
}