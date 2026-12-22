use super::{Actor, App, Arc, Duration, Instant, Views, Wait, lock, read, start};

const WARM_EVERY: Duration = Duration::from_secs(60);
const FOLLOWED: Duration = Duration::from_secs(15);
const FOLLOW_EVERY: Duration = Duration::from_millis(200);
const QUIET: Duration = Duration::from_secs(3);

pub(in crate::workspace::server) async fn follow(app: Arc<App>) {
    let (mut last, mut changed) = (None, None::<Instant>);
    loop {
        let seen = app.revision();
        if seen != last {
            if changed.is_none_or(|at| at.elapsed() >= QUIET) {
                app.views.follow();
            }
            changed = Some(Instant::now());
        }
        last = seen;
        tokio::time::sleep(FOLLOW_EVERY).await;
    }
}

pub(in crate::workspace::server) async fn keep_open(app: Arc<App>) {
    let commander = Actor("commander".into());
    loop {
        let began = Instant::now();
        for kind in ["first", "board"] {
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
    pub(super) fn follow(&self) {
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
            if slot.flights.is_empty() {
                slot.requested += 1;
                let ticket = slot.requested;
                start(inner, key, &source, slot, ticket);
            }
        }
    }

    pub(in crate::workspace::server) fn opened(&self) {
        for (key, slot) in lock(&self.0).iter_mut() {
            if key.starts_with("board ") {
                slot.opened = Some(Instant::now());
            }
        }
    }
}
