use super::{
    generated::{self, ViewAction, ViewState},
    types::*,
};
use axum::http::{HeaderMap, StatusCode};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path};

const LIFETIME: u64 = 15 * 60 * 1000;
pub const COOKIE: &str = "ac_file_read";

struct Record {
    actor: String,
    credential: String,
    secret: String,
    state: ViewState,
    expires: u64,
}

#[derive(Default)]
pub struct Sessions {
    serial: u64,
    records: HashMap<String, Record>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Reserve,
    Activate { id: String },
    Renew { id: String },
    Close { id: String },
}

#[derive(Serialize)]
pub struct Receipt {
    pub id: String,
    pub epoch: String,
    pub state: ViewState,
    pub expires: Option<u64>,
}

pub fn cookie_path(id: &str) -> String {
    format!("/agent-company/api/files/view/{id}/")
}

impl Sessions {
    fn prune(&mut self, time: u64) {
        self.records.retain(|_, r| r.expires > time);
    }
    pub fn apply(
        &mut self,
        epoch: &str,
        actor: &str,
        credential: &str,
        command: Command,
        time: u64,
    ) -> Result<(Receipt, Option<String>)> {
        self.prune(time);
        let binding = crate::storage::digest(credential.as_bytes());
        let (id, action) = match command {
            Command::Reserve => {
                if self.records.len() >= 128
                    || self.records.values().filter(|r| r.actor == actor).count() >= 8
                {
                    return Err(Error::new(
                        StatusCode::TOO_MANY_REQUESTS,
                        "capacity",
                        "Close another file viewer or wait for its expiry before opening another.",
                    ));
                }
                self.serial = self.serial.checked_add(1).ok_or_else(Error::unavailable)?;
                let id = format!("{epoch}-{}", self.serial);
                self.records.insert(
                    id.clone(),
                    Record {
                        actor: actor.into(),
                        credential: binding,
                        secret: random()?,
                        state: ViewState::Reserved,
                        expires: time + LIFETIME,
                    },
                );
                return Ok((
                    Receipt {
                        id,
                        epoch: epoch.into(),
                        state: ViewState::Reserved,
                        expires: Some(time + LIFETIME),
                    },
                    None,
                ));
            }
            Command::Activate { id } => (id, ViewAction::Activate),
            Command::Renew { id } => (id, ViewAction::Renew),
            Command::Close { id } => (id, ViewAction::Close),
        };
        if id.len() > 100 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err(Error::auth());
        }
        if let Some(r) = self.records.get(&id)
            && (r.actor != actor || r.credential != binding)
        {
            return Err(Error::auth());
        }
        let state = self.records.get(&id).map_or(ViewState::Absent, |r| r.state);
        let next = generated::view_step(state, action).ok_or_else(Error::auth)?;
        if next == ViewState::Absent {
            self.records.remove(&id);
            let cookie = format!(
                "{COOKIE}=; Path={}; HttpOnly; Secure; SameSite=Strict; Max-Age=0",
                cookie_path(&id)
            );
            return Ok((
                Receipt {
                    id,
                    epoch: epoch.into(),
                    state: next,
                    expires: None,
                },
                Some(cookie),
            ));
        }
        let r = self.records.get_mut(&id).ok_or_else(Error::auth)?;
        if state == ViewState::Reserved || action == ViewAction::Renew {
            r.expires = time + LIFETIME;
        }
        r.state = next;
        let cookie = format!(
            "{COOKIE}={}; Path={}; HttpOnly; Secure; SameSite=Strict; Max-Age={}",
            r.secret,
            cookie_path(&id),
            (r.expires - time) / 1000
        );
        Ok((
            Receipt {
                id,
                epoch: epoch.into(),
                state: next,
                expires: Some(r.expires),
            },
            Some(cookie),
        ))
    }
    pub fn owned(&mut self, id: &str, actor: &str, credential: &str, time: u64) -> Result<()> {
        self.prune(time);
        let r = self.records.get(id).ok_or_else(Error::auth)?;
        if r.actor != actor
            || r.credential != crate::storage::digest(credential.as_bytes())
            || !generated::view_authorizes(r.state)
        {
            return Err(Error::auth());
        }
        Ok(())
    }
    pub fn authenticate(
        &mut self,
        id: &str,
        headers: &HeaderMap,
        store: &Path,
        time: u64,
    ) -> Result<String> {
        self.prune(time);
        let r = self.records.get(id).ok_or_else(Error::auth)?;
        let cookies = headers
            .get("cookie")
            .and_then(|h| h.to_str().ok())
            .unwrap_or("");
        let matching = cookies
            .split(';')
            .filter_map(|c| c.trim().split_once('='))
            .any(|(k, v)| {
                k == COOKIE
                    && crate::storage::digest(v.as_bytes())
                        == crate::storage::digest(r.secret.as_bytes())
            });
        if !matching
            || !generated::view_authorizes(r.state)
            || !super::super::credentials::matches_digest(store, &r.actor, &r.credential)
        {
            return Err(Error::auth());
        }
        Ok(r.actor.clone())
    }
}
