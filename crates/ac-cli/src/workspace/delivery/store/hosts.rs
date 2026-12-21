use super::{Delivery, NOW, Result, generated, overlord};
use rusqlite::Connection;

pub(in crate::workspace) mod reach;

pub(super) fn runs(provider: &str, pane: &overlord::Pane) -> bool {
    pane.session_id
        .as_deref()
        .is_some_and(|id| generated::runs(provider, id))
}

/// One overlord host's sessions reading: the panes when it answered, else the failure.
pub(super) struct HostRead {
    pub(super) name: String,
    pub(super) base: String,
    pub(super) panes: Option<Vec<overlord::Pane>>,
    pub(super) problem: String,
    pub(super) mismatched: bool,
}

impl HostRead {
    pub(super) fn busy(&self, local: &Self, pane: &overlord::Pane) -> String {
        if self.name == local.name {
            return pane.state.clone();
        }
        let state = match pane.state.as_str() {
            word @ ("working" | "needs_you") => word,
            _ => "",
        };
        if !self
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || !overlord::pane_id(&pane.pane)
        {
            return state.to_owned();
        }
        let location = format!("Overlord {} {}", self.name, pane.pane);
        if state.is_empty() {
            location
        } else {
            format!("{state} · {location}")
        }
    }
}

pub(super) fn read_host(base: String, name: String) -> HostRead {
    match overlord::sessions(&base) {
        Ok(panes) => HostRead {
            name,
            base,
            panes: Some(panes),
            problem: String::new(),
            mismatched: false,
        },
        Err(error) => HostRead {
            name,
            base,
            panes: None,
            problem: error.to_string(),
            mismatched: false,
        },
    }
}
/// The controller's own host first, then each peer overlord lists over the tailnet.
pub(super) fn read_hosts(base: Option<&str>) -> Vec<HostRead> {
    let Some(base) = base else {
        return vec![];
    };
    overlord::hosts(base)
        .unwrap_or_else(|_| vec![(String::new(), base.to_owned())])
        .into_iter()
        .map(|(name, url)| read_host(url, name))
        .collect()
}

pub(super) fn observe(db: &Connection, hosts: &[HostRead], open: Vec<Delivery>) -> Result<()> {
    for delivery in open {
        let panes = match &delivery.host {
            Some(name) => hosts
                .iter()
                .find(|host| host.name == *name)
                .and_then(|host| host.panes.as_deref()),
            None => hosts.first().and_then(|host| host.panes.as_deref()),
        };
        if panes.is_some_and(|panes| {
            panes.iter().any(|pane| {
                let named = pane.latest_request.as_deref().unwrap_or_default();
                generated::seen(
                    runs(&delivery.provider_session, pane),
                    pane.state_approx,
                    named.contains(&delivery.id),
                )
            })
        }) {
            db.execute(
                &format!("UPDATE workspace_deliveries SET seen_at=({NOW}) WHERE id=?1"),
                [&delivery.id],
            )?;
        }
    }
    Ok(())
}

/// The first pane on this host that runs the session, if the host answered with one.
pub(super) fn matching_pane<'a>(host: &'a HostRead, provider: &str) -> Option<&'a overlord::Pane> {
    host.panes
        .as_deref()
        .and_then(|panes| panes.iter().find(|pane| runs(provider, pane)))
}
