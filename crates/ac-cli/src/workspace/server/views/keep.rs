use super::{Actor, App, Arc, Duration, Instant, Wait, read};

const WARM_EVERY: Duration = Duration::from_secs(60);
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
            let _ = read(&app, &commander, kind, None, Wait::Fresh).await;
        }
        let rest = WARM_EVERY.max(10 * began.elapsed());
        let _ = tokio::time::timeout(rest, app.views.0.wake.notified()).await;
    }
}
