use super::{App, Arc, Duration, Result};

pub(in crate::workspace::server) fn start(app: Arc<App>) {
    super::super::clock::named("notifications", move || {
        use std::sync::atomic::Ordering;
        let mut last = None;
        loop {
            let revision = app.revision();
            let generation = app.push_generation.load(Ordering::Acquire);
            let now = std::time::Instant::now();
            if revision.is_none()
                || last.is_none_or(|(seen, settings, until)| {
                    seen != revision || settings != generation || now >= until
                })
            {
                let pass = || -> Result<Duration> {
                    let direct = app.direct()?;
                    crate::workspace::push::dispatch::tick(
                        &app.root,
                        &app.origin,
                        app.overlord.as_ref().map(|(base, _)| base.as_str()),
                        &direct,
                        &app.push_lock,
                        || app.views.announce("commander"),
                    )
                };
                let wait = match pass() {
                    Ok(wait) => wait,
                    Err(error) => {
                        eprintln!("Agent Company could not send notifications: {error}");
                        Duration::from_secs(60)
                    }
                };
                last = Some((revision, generation, now + wait));
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
