use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use freya::prelude::{WritableUtils, spawn_forever};

use super::ui::{Dialog, Ui};
use crate::crash;
use crate::progress::{self, Progress, Report};
use crate::session;

static STOP: AtomicBool = AtomicBool::new(false);
const SLOW_AFTER: Duration = Duration::from_millis(200);

pub fn run<T: Send + 'static>(
    ui: Ui,
    label: &str,
    work: impl FnOnce(Report) -> anyhow::Result<T> + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    start(ui, label, false, work, done);
}

pub fn run_stoppable<T: Send + 'static>(
    ui: Ui,
    label: &str,
    work: impl FnOnce(Report) -> anyhow::Result<T> + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    start(ui, label, true, work, done);
}

#[must_use]
pub fn reject_busy(ui: Ui) -> bool {
    let Some(running) = ui.busy.peek().clone() else {
        return false;
    };
    let mut dialog = ui.dialog;
    dialog.set(Dialog::Notice(format!(
        "ufk is busy: {}. Try again when it ends.",
        running.step
    )));
    true
}

pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}

fn start<T: Send + 'static>(
    ui: Ui,
    label: &str,
    stoppable: bool,
    work: impl FnOnce(Report) -> anyhow::Result<T> + Send + 'static,
    done: impl FnOnce(T) + 'static,
) {
    let mut busy = ui.busy;
    let mut error = ui.error;
    if reject_busy(ui) {
        return;
    }
    busy.set(Some(Progress {
        done: 0,
        total: 0,
        step: label.to_string(),
    }));
    error.set(None);
    let mut done_line = ui.done;
    done_line.set(None);
    let mut can_stop = ui.stoppable;
    can_stop.set(stoppable);
    STOP.store(false, Ordering::Relaxed);
    let (sender, receiver) = async_channel::unbounded::<Progress>();
    let finished = Rc::new(Cell::new(false));
    let listening = Rc::clone(&finished);
    let waiting = Rc::clone(&finished);
    let mut slow = ui.slow;
    spawn_forever(async move {
        blocking::unblock(|| thread::sleep(SLOW_AFTER)).await;
        if !waiting.get() {
            slow.set(true);
        }
    });
    spawn_forever(async move {
        while let Ok(mut progress) = receiver.recv().await {
            if listening.get() {
                break;
            }
            while let Ok(newer) = receiver.try_recv() {
                progress = newer;
            }
            busy.set(Some(progress));
        }
    });
    spawn_forever(async move {
        let result = blocking::unblock(move || {
            let report = |progress: Progress| {
                let _ = sender.try_send(progress);
                !STOP.load(Ordering::Relaxed)
            };
            crash::catch(|| work(&report))
        })
        .await;
        if result
            .as_ref()
            .is_err_and(|failure| !failure.is::<progress::Stopped>())
        {
            reload_view(ui).await;
        }
        finished.set(true);
        busy.set(None);
        slow.set_if_modified(false);
        can_stop.set(false);
        match result {
            Ok(value) => done(value),
            Err(failure) if failure.is::<progress::Stopped>() => {
                done_line.set(Some("Stopped".to_string()));
            }
            Err(failure) => error.set(Some(crash::describe(&failure))),
        }
    });
}

pub async fn read_aside<T: Send + 'static>(
    read: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    blocking::unblock(move || crash::catch(read)).await
}

async fn reload_view(ui: Ui) {
    let Some(record) = ui.view.peek().as_ref().map(|game| game.record.clone()) else {
        return;
    };
    let mut view = ui.view;
    if let Ok(fresh) = read_aside(move || session::open_game(&record)).await {
        view.set(Some(fresh));
    }
}
