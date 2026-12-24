use ring::rand::{SecureRandom, SystemRandom};
use sha2::{Digest, Sha256};

pub fn generate_token() -> String {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("CSPRNG unavailable");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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