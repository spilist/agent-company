use super::{
    Actor, App, Arc, Duration, Flight, Inner, Instant, Slot, Source, Views, Wait, lock, read, run,
    trim,
};

const WARM_EVERY: Duration = Duration::from_secs(60);
pub(super) const FOLLOWED: Duration = Duration::from_secs(15);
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

pub(in crate::workspace::server) struct Turn(#[allow(dead_code)] tokio::sync::OwnedSemaphorePermit);

async fn turn(inner: &Inner) -> Turn {
    let next = inner.builds.clone().acquire_owned();
    tokio::pin!(next);
    let taken = match tokio::time::timeout(inner.expiry / 20, &mut next).await {
        Ok(taken) => taken,
        Err(_) => tokio::select! {
            taken = next => taken,
            taken = inner.late.clone().acquire_owned() => taken,
        },
    };
    Turn(taken.expect("the turns are never closed"))
}

impl Views {
    pub(in crate::workspace::server) async fn turn(&self) -> Turn {
        turn(&self.0).await
    }
}

impl Slot {
    pub(super) fn give_back(&mut self, grace: Duration) {
        if self.waiters > 0 || self.used.elapsed() < grace {
            return;
        }
        let before = self.flights.len();
        self.flights.retain(|flight| {
            let queued = flight.queued.as_ref();
            queued.inspect(|task| task.abort()).is_none()
        });
        if self.flights.len() < before {
            let coming = self.flights.iter().map(|flight| flight.covers).max();
            self.requested = self.finished.max(coming.unwrap_or(0));
        }
    }
}

pub(super) fn start(
    inner: &Arc<Inner>,
    key: &str,
    source: &Arc<Source>,
    slot: &mut Slot,
    covers: u64,
) {
    let (began, revision) = (Instant::now(), (source.revision)());
    let taken = inner.builds.clone().try_acquire_owned().ok().map(Turn);
    let (views, key, source) = (inner.clone(), key.to_owned(), source.clone());
    let queued = match taken {
        Some(turn) => {
            tokio::task::spawn_blocking(move || run(&views, &key, &source, &turn, covers, began));
            None
        }
        None => {
            let task = tokio::spawn(async move {
                let turn = turn(&views).await;
                tokio::task::spawn_blocking(move || {
                    if let Some(began) = leave_queue(&views, &key, &source, covers) {
                        run(&views, &key, &source, &turn, covers, began);
                    }
                });
            });
            Some(task.abort_handle())
        }
    };
    slot.flights.push(Flight {
        queued,
        covers,
        began,
        revision,
    });
}

fn leave_queue(inner: &Inner, key: &str, source: &Source, covers: u64) -> Option<Instant> {
    let (revision, began) = ((source.revision)(), Instant::now());
    let mut slots = lock(inner);
    trim(inner, &mut slots);
    let mut flights = slots.get_mut(key)?.flights.iter_mut();
    let flight = flights.find(|flight| flight.covers == covers)?;
    (flight.queued, flight.began, flight.revision) = (None, began, revision);
    Some(began)
}
