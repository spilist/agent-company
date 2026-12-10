//! Direct Web Push for subscriptions scoped to the ac page.
//!
//! The cryptographic primitives in `crypto.rs` are adapted from the vendored
//! Overlord implementation under its MIT licence. State belongs to the ac
//! store, not to Overlord. One `Direct` must be shared by all callers in a
//! controller process; its lock serializes updates to the bounded file.

#[path = "crypto.rs"]
mod crypto;

use axum::http::Uri;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use crypto::{Subscription, VapidKeys};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

// One extra slot permits an atomic route switch for the sixteenth device.
const MAX_SUBSCRIPTIONS: usize = 17;
const MAX_PAYLOAD: usize = 3993; // RFC 8291 record: 86-byte header, 1-byte delimiter, 16-byte tag.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Serialize, Deserialize)]
struct State {
    vapid: VapidKeys,
    subscriptions: Vec<Subscription>,
}

pub(in crate::workspace) struct Direct {
    path: PathBuf,
    state: Mutex<State>,
}

/// Permit only known public browser push services. No userinfo, custom port,
/// IP literal, redirect, or arbitrary host can become a server-side request.
fn endpoint_allowed(endpoint: &str) -> bool {
    if endpoint.len() > 2048 || endpoint.contains('@') || endpoint.contains('#') {
        return false;
    }
    let Ok(uri) = endpoint.parse::<Uri>() else {
        return false;
    };
    if uri.scheme_str() != Some("https") {
        return false;
    }
    let Some(authority) = uri.authority() else {
        return false;
    };
    if authority.port_u16().is_some() {
        return false;
    }
    let host = authority.host().to_ascii_lowercase();
    host == "fcm.googleapis.com"
        || host == "updates.push.services.mozilla.com"
        || host == "web.push.apple.com"
        || host.ends_with(".push.apple.com")
        || host.ends_with(".notify.windows.com")
}

fn validate(sub: &Subscription) -> Result<()> {
    if !endpoint_allowed(&sub.endpoint) {
        return Err("Unsupported web push endpoint".into());
    }
    let key = B64.decode(&sub.p256dh)?;
    let auth = B64.decode(&sub.auth)?;
    if key.len() != 65 || auth.len() != 16 || p256::PublicKey::from_sec1_bytes(&key).is_err() {
        return Err("Invalid web push subscription keys".into());
    }
    Ok(())
}

fn save(path: &Path, state: &State) -> Result<fs::File> {
    let parent = path.parent().ok_or("Missing push store directory")?;
    let directory = fs::File::open(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut file, state)?;
    file.flush()?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(directory)
}

impl Direct {
    /// `root` is the private, existing workspace store directory.
    pub(in crate::workspace) fn open(root: &Path) -> Result<Self> {
        let path = root.join("direct-push.json");
        let state = match fs::read(&path) {
            Ok(bytes) => {
                let state: State = serde_json::from_slice(&bytes)?;
                if state.subscriptions.len() > MAX_SUBSCRIPTIONS {
                    return Err("Push subscription limit exceeded".into());
                }
                for sub in &state.subscriptions {
                    validate(sub)?;
                }
                // Refuse corrupt/mismatched keys instead of rotating and silently
                // invalidating every registered browser.
                let secret = B64.decode(&state.vapid.private_key)?;
                let secret = p256::SecretKey::from_slice(&secret)?;
                use p256::elliptic_curve::sec1::ToSec1Point;
                if B64.encode(secret.public_key().to_sec1_point(false).as_bytes())
                    != state.vapid.public_key
                {
                    return Err("Push VAPID key mismatch".into());
                }
                state
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let (secret, public) = crypto::generate_p256()?;
                let state = State {
                    vapid: VapidKeys {
                        private_key: B64.encode(secret.to_bytes()),
                        public_key: B64.encode(public),
                    },
                    subscriptions: Vec::new(),
                };
                save(&path, &state)?.sync_all()?;
                state
            }
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            path,
            state: Mutex::new(state),
        })
    }

    pub(in crate::workspace) fn public_key(&self) -> Result<String> {
        Ok(self
            .state
            .lock()
            .map_err(|_| "Push state lock poisoned")?
            .vapid
            .public_key
            .clone())
    }

    /// Whether the selected route still has a direct subscription; useful for
    /// reporting interrupted enrollment without exposing the subscription keys.
    pub(in crate::workspace) fn contains(&self, endpoint: &str) -> Result<bool> {
        let state = self.state.lock().map_err(|_| "Push state lock poisoned")?;
        Ok(state
            .subscriptions
            .iter()
            .any(|sub| sub.endpoint == endpoint))
    }

    /// Upsert is idempotent; reject a full store rather than silently evicting
    /// a different device. The browser supplies JSON {endpoint,p256dh,auth}.
    pub(in crate::workspace) fn subscribe(&self, value: serde_json::Value) -> Result<()> {
        let sub: Subscription = serde_json::from_value(value)?;
        validate(&sub)?;
        let mut state = self.state.lock().map_err(|_| "Push state lock poisoned")?;
        let mut next = State {
            vapid: state.vapid.clone(),
            subscriptions: state.subscriptions.clone(),
        };
        if let Some(existing) = next
            .subscriptions
            .iter_mut()
            .find(|s| s.endpoint == sub.endpoint)
        {
            *existing = sub;
        } else {
            if next.subscriptions.len() >= MAX_SUBSCRIPTIONS {
                return Err("Push subscription limit reached".into());
            }
            next.subscriptions.push(sub);
        }
        let directory = save(&self.path, &next)?;
        *state = next;
        directory.sync_all()?;
        Ok(())
    }

    pub(in crate::workspace) fn unsubscribe(&self, endpoint: &str) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| "Push state lock poisoned")?;
        let mut next = State {
            vapid: state.vapid.clone(),
            subscriptions: state.subscriptions.clone(),
        };
        next.subscriptions.retain(|s| s.endpoint != endpoint);
        let directory = save(&self.path, &next)?;
        *state = next;
        directory.sync_all()?;
        Ok(())
    }

    /// Remove subscriptions not selected by any committed device route. Call
    /// while holding the routing lock, before allocating a replacement and
    /// after committing the switch. This also recovers an interrupted switch.
    pub(in crate::workspace) fn reconcile(&self, selected: &[String]) -> Result<()> {
        let mut state = self.state.lock().map_err(|_| "Push state lock poisoned")?;
        let mut next = State {
            vapid: state.vapid.clone(),
            subscriptions: state.subscriptions.clone(),
        };
        next.subscriptions
            .retain(|sub| selected.contains(&sub.endpoint));
        if next.subscriptions.len() != state.subscriptions.len() {
            let directory = save(&self.path, &next)?;
            *state = next;
            directory.sync_all()?;
        }
        Ok(())
    }

    /// Sends to exactly the registered endpoint selected by the caller.
    /// HTTP 404/410 is returned to the caller to reconcile routing state; it is
    /// never silently turned into success. Network errors are also returned.
    pub(in crate::workspace) fn send(&self, endpoint: &str, payload: &[u8]) -> Result<u16> {
        if payload.len() > MAX_PAYLOAD {
            return Err("Push payload too large".into());
        }
        let (vapid, sub) = {
            let state = self.state.lock().map_err(|_| "Push state lock poisoned")?;
            let sub = state
                .subscriptions
                .iter()
                .find(|s| s.endpoint == endpoint)
                .ok_or("Unknown push subscription")?
                .clone();
            (state.vapid.clone(), sub)
        };
        validate(&sub)?;
        let encrypted = crypto::encrypt_payload(&sub, payload)?;
        let auth = crypto::vapid_auth_header(&vapid, endpoint)?;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(8)))
            .build()
            .into();
        let response = agent
            .post(endpoint)
            .header("Authorization", auth)
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("TTL", "120")
            .header("Urgency", "high")
            .send(encrypted.as_slice())?;
        Ok(response.status().as_u16())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn subscription(endpoint: &str) -> serde_json::Value {
        let (_, key) = crypto::generate_p256().unwrap();
        json!({"endpoint":endpoint,"p256dh":B64.encode(key),"auth":B64.encode([1u8;16])})
    }

    #[test]
    fn subscriptions_are_private_bounded_and_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let store = Direct::open(dir.path()).unwrap();
        let key = store.public_key().unwrap();
        for n in 0..MAX_SUBSCRIPTIONS {
            store
                .subscribe(subscription(&format!("https://fcm.googleapis.com/{n}")))
                .unwrap();
        }
        assert!(
            store
                .subscribe(subscription("https://fcm.googleapis.com/overflow"))
                .is_err()
        );
        drop(store);
        let store = Direct::open(dir.path()).unwrap();
        assert_eq!(store.public_key().unwrap(), key);
        assert_eq!(
            store.state.lock().unwrap().subscriptions.len(),
            MAX_SUBSCRIPTIONS
        );
        let selected: Vec<_> = (1..MAX_SUBSCRIPTIONS)
            .map(|n| format!("https://fcm.googleapis.com/{n}"))
            .collect();
        store.reconcile(&selected).unwrap();
        assert!(!store.contains("https://fcm.googleapis.com/0").unwrap());
        assert!(store.contains("https://fcm.googleapis.com/1").unwrap());
        assert_eq!(
            store.state.lock().unwrap().subscriptions.len(),
            MAX_SUBSCRIPTIONS - 1
        );
        store
            .subscribe(subscription("https://fcm.googleapis.com/new"))
            .unwrap();
        // The transient seventeenth entry survives restart and is reconciled
        // against the committed route set after a crash.
        drop(store);
        let store = Direct::open(dir.path()).unwrap();
        store.reconcile(&selected).unwrap();
        assert_eq!(
            store.state.lock().unwrap().subscriptions.len(),
            MAX_SUBSCRIPTIONS - 1
        );
        store.unsubscribe("https://fcm.googleapis.com/1").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(dir.path().join("direct-push.json"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o077,
                0
            );
        }
    }

    #[test]
    fn endpoints_cannot_address_arbitrary_hosts() {
        assert!(endpoint_allowed("https://fcm.googleapis.com/send/token"));
        assert!(endpoint_allowed("https://web.push.apple.com/abc"));
        for bad in [
            "http://fcm.googleapis.com/x",
            "https://127.0.0.1/x",
            "https://fcm.googleapis.com.evil.test/x",
            "https://fcm.googleapis.com@127.0.0.1/x",
            "https://fcm.googleapis.com:443/x",
            "https://updates.push.services.mozilla.com/#x",
        ] {
            assert!(!endpoint_allowed(bad), "{bad}");
        }
    }

    #[test]
    fn invalid_keys_and_corrupt_vapid_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Direct::open(dir.path()).unwrap();
        assert!(store.subscribe(json!({"endpoint":"https://fcm.googleapis.com/x","p256dh":B64.encode([0u8;65]),"auth":B64.encode([0u8;16])})).is_err());
        drop(store);
        let path = dir.path().join("direct-push.json");
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        value["vapid"]["public_key"] = json!("wrong");
        fs::write(path, serde_json::to_vec(&value).unwrap()).unwrap();
        assert!(Direct::open(dir.path()).is_err());
    }
}
