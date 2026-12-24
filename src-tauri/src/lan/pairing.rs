use serde::{Deserialize, Serialize};

use super::constants::PAIR_EXPIRY_SECS;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PairStatus {
    Pending,
    Allowed,
    Denied,
    Expired,
}

#[derive(Debug, Clone)]
pub struct PairRequest {
    pub id: String,
    pub client_name: String,
    pub client_address: String,
    pub created_at: i64,
    pub status: PairStatus,
    pub token: Option<String>,
}

#[derive(Debug, Default)]
pub struct PairingState {
    pending: Option<PairRequest>,
    counter: u64,
}

impl PairingState {
    pub fn begin_pair(&mut self, client_name: String, client_address: String, now: i64) -> Result<String, String> {
        self.expire_old(now);
        if self.pending.as_ref().is_some_and(|p| p.status == PairStatus::Pending) {
            return Err("Another device is waiting for approval.".into());
        }
        self.counter = self.counter.saturating_add(1);
        let id = super::auth::generate_token();
        self.pending = Some(PairRequest {
            id: id.clone(),
            client_name,
            client_address,
            created_at: now,
            status: PairStatus::Pending,
            token: None,
        });
        Ok(id)
    }

    pub fn pending_for_ui(&self, now: i64) -> Option<PairRequest> {
        self.pending.as_ref().and_then(|p| {
            if p.status == PairStatus::Pending && now - p.created_at > PAIR_EXPIRY_SECS {
                return None;
            }
            if p.status == PairStatus::Pending {
                Some(p.clone())
            } else {
                None
            }
        })
    }

    pub fn poll_from(&mut self, request_id: &str, peer: &str, now: i64) -> Result<PairPoll, String> {
        let Some(req) = self.pending.as_ref() else {
            return Err("No pairing request.".into());
        };
        if req.id != request_id {
            return Err("Unknown pairing request.".into());
        }
        if req.client_address != peer {
            return Err("Pairing request is bound to another address.".into());
        }
        match req.status {
            PairStatus::Pending if now - req.created_at > PAIR_EXPIRY_SECS => {
                self.pending = None;
                Ok(PairPoll {
                    status: PairStatus::Expired,
                    token: None,
                })
            }
            PairStatus::Pending => Ok(PairPoll {
                status: PairStatus::Pending,
                token: None,
            }),
            PairStatus::Allowed => {
                let token = req.token.clone();
                self.pending = None;
                Ok(PairPoll {
                    status: PairStatus::Allowed,
                    token,
                })
            }
            PairStatus::Denied => {
                self.pending = None;
                Ok(PairPoll {
                    status: PairStatus::Denied,
                    token: None,
                })
            }
            PairStatus::Expired => Ok(PairPoll {
                status: PairStatus::Expired,
                token: None,
            }),
        }
    }

    pub fn allow(&mut self, request_id: &str, token: String) -> Result<(), String> {
        let Some(req) = self.pending.as_mut() else {
            return Err("No pairing request.".into());
        };
        if req.id != request_id {
            return Err("Unknown pairing request.".into());
        }
        if req.status != PairStatus::Pending {
            return Err("That pairing request is no longer pending.".into());
        }
        req.status = PairStatus::Allowed;
        req.token = Some(token);
        Ok(())
    }

    pub fn deny(&mut self, request_id: &str) -> Result<(), String> {
        let Some(req) = self.pending.as_mut() else {
            return Err("No pairing request.".into());
        };
        if req.id != request_id {
            return Err("Unknown pairing request.".into());
        }
        req.status = PairStatus::Denied;
        Ok(())
    }

    fn expire_old(&mut self, now: i64) {
        if let Some(req) = &self.pending {
            if req.status == PairStatus::Pending && now - req.created_at > PAIR_EXPIRY_SECS {
                self.pending = None;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairPoll {
    pub status: PairStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pending_and_expiry() {
        let mut state = PairingState::default();
        let id = state
            .begin_pair("PC".into(), "192.168.1.2".into(), 100)
            .unwrap();
        assert!(state.begin_pair("Other".into(), "10.0.0.2".into(), 101).is_err());
        let poll = state.poll_from(&id, "192.168.1.2", 100).unwrap();
        assert_eq!(poll.status, PairStatus::Pending);
        let poll = state
            .poll_from(&id, "192.168.1.2", 100 + PAIR_EXPIRY_SECS + 1)
            .unwrap();
        assert_eq!(poll.status, PairStatus::Expired);
    }

    #[test]
    fn allow_issues_token() {
        let mut state = PairingState::default();
        let id = state
            .begin_pair("PC".into(), "192.168.1.2".into(), 1)
            .unwrap();
        state.allow(&id, "tok".into()).unwrap();
        let poll = state.poll_from(&id, "192.168.1.2", 2).unwrap();
        assert_eq!(poll.status, PairStatus::Allowed);
        assert_eq!(poll.token.as_deref(), Some("tok"));
    }
}