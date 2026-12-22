use super::{Actor, App, Arc, Duration, HashMap, Instant, Views, Wait, lock, read, start};

const WARM_EVERY: Duration = Duration::from_secs(60);
const FOLLOWED: Duration = Duration::from_secs(15);
const FOLLOW_EVERY: Duration = Duration::from_millis(200);

pub(in crate::workspace::server) async fn follow(app: Arc<App>) {
    let mut last = None;
    loop {
        let seen = app.revision();
        if let Some(seen) = seen.filter(|_| seen != last) {
            app.views.follow(seen);
        }
        last = seen;
        tokio::time::sleep(FOLLOW_EVERY).await;
    }
}

pub(in crate::workspace::server) async fn keep_open(app: Arc<App>) {
    let commander = Actor("commander".into());
    loop {
        let began = Instant::now();
        for kind in ["board", "first"] {
            let _ = read(
                &app,
                &commander,
                kind,
                None,
                Default::default(),
                Wait::Fresh,
            )
            .await;
        }
        let rest = WARM_EVERY.max(10 * began.elapsed());
        let _ = tokio::time::timeout(rest, app.views.0.wake.notified()).await;
    }
}

impl Views {
    pub(super) fn follow(&self, seen: i64) {
        let inner = &self.0;
        for (key, slot) in lock(inner).iter_mut() {
            let Some((_, source)) = slot
                .page
                .as_ref()
                .filter(|(read, _)| read.elapsed() < FOLLOWED)
            else {
                continue;
            };
            let source = source.clone();
            if slot
                .flights
                .iter()
                .all(|flight| flight.revision < Some(seen))
            {
                slot.requested += 1;
                if slot.flights.is_empty() {
                    let ticket = slot.requested;
                    start(inner, key, &source, slot, ticket);
                }
            }
        }
    }

    pub(in crate::workspace::server) fn opened(&self, uri: &axum::http::Uri) {
        let last = uri.path().rsplit('/').find(|part| !part.is_empty());
        let named = format!(
            "/?at={}&{}",
            last.unwrap_or_default(),
            uri.query().unwrap_or("")
        );
        let named = named.parse().ok().and_then(|uri| {
            axum::extract::Query::<HashMap<String, String>>::try_from_uri(&uri).ok()
        });
        let lacking = named.is_some_and(|named| {
            let slots = lock(&self.0);
            let held = slots
                .get("board commander")
                .and_then(|slot| slot.held.as_ref());
            let mut names = ["at", "decision"]
                .iter()
                .filter_map(|name| named.get(*name))
                .filter(|name| !name.is_empty());
            names.any(|name| held.is_none_or(|held| !held.answer.names.contains(name)))
        });
        if lacking {
            self.announce("commander");
        }
    }
}
