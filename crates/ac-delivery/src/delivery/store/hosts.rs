use super::{Delivery, Receiver, Result, generated, overlord};
use rusqlite::Connection;

pub mod reach;

pub(super) fn runs(provider: &str, pane: &overlord::Pane) -> bool {
    pane.session_id
        .as_deref()
        .is_some_and(|id| generated::runs(provider, id))
}

/// One overlord host's sessions reading: the panes when it answered, else the failure.
pub(in crate::delivery) struct HostRead {
    pub(super) name: String,
    pub(in crate::delivery) base: String,
    pub(super) panes: Option<Vec<overlord::Pane>>,
    pub(super) problem: String,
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
    let (panes, problem) = match overlord::sessions(&base) {
        Ok(panes) => (Some(panes), String::new()),
        Err(error) => (None, overlord::problem(error.as_ref())),
    };
    HostRead {
        name,
        base,
        panes,
        problem,
    }
}
/// The controller's own host first, then each peer overlord lists over the tailnet.
pub(super) fn read_hosts(base: Option<&str>) -> Vec<HostRead> {
    let Some(base) = base else {
        return vec![];
    };
    let (listed, problem) = match overlord::hosts(base) {
        Ok((listed, false)) => (listed, String::new()),
        Ok((listed, true)) => (listed, "overlord roster: incomplete peer list".into()),
        Err(error) => (
            vec![(String::new(), base.to_owned())],
            format!("overlord roster: {}", overlord::problem(error.as_ref())),
        ),
    };
    let mut hosts: Vec<HostRead> = listed
        .into_iter()
        .map(|(name, url)| read_host(url, name))
        .collect();
    if !problem.is_empty() {
        hosts.push(HostRead {
            name: String::new(),
            base: String::new(),
            panes: None,
            problem,
        });
    }
    hosts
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
                "UPDATE workspace_deliveries SET seen_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1",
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

fn facts<'a>(panes: impl Iterator<Item = &'a overlord::Pane>) -> Vec<generated::Pane> {
    panes
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect()
}

pub(in crate::delivery) fn verdict<'a>(
    hosts: &'a [HostRead],
    provider: &str,
    flying: bool,
) -> (Receiver, Option<(&'a HostRead, &'a overlord::Pane)>) {
    let mut holding = hosts
        .iter()
        .filter_map(|host| Some((host, matching_pane(host, provider)?)));
    let first = holding.next();
    let panes = first.and_then(|(host, _)| host.panes.as_deref());
    let panes = panes.unwrap_or_default().iter();
    let answered: Vec<bool> = hosts.iter().map(|host| host.panes.is_some()).collect();
    let known = generated::addressed(
        !hosts.is_empty(),
        generated::down(&answered),
        holding.next().is_some(),
        &facts(panes.filter(|pane| runs(provider, pane))),
        flying,
    );
    (known, first)
}
