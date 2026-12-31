//! One FIFO per open project. A submitted turn owns its cancellation signal,
//! progress and reply. Waiting turns consume no threads and can be removed
//! immediately. Workers drain the queue without depending on UI polling.
use crate::{Result, tr};
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

const PARALLELISM: usize = 4;

#[derive(Clone)]
pub(super) struct Scheduler(Arc<Mutex<Queue>>);

struct Queue {
    limit: usize,
    active: Vec<Arc<Control>>,
    waiting: VecDeque<Work>,
}

#[derive(Default)]
struct Control {
    started: OnceLock<Instant>,
    finished: OnceLock<Instant>,
    stop: AtomicBool,
}

struct Work {
    control: Arc<Control>,
    run: Box<dyn FnOnce() + Send>,
}

type Reply<T> = std::result::Result<T, String>;

/// Optional per-submission hook. Runs off the queue lock, before any task code.
pub(super) type Dispatch = Option<Box<dyn FnOnce() -> Result<()> + Send>>;

pub(super) struct Handle<T> {
    scheduler: Scheduler,
    control: Arc<Control>,
    pub(super) events: Receiver<&'static str>,
    reply: Option<Receiver<Reply<T>>>,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new(PARALLELISM)
    }
}

impl Scheduler {
    pub(super) fn new(limit: usize) -> Self {
        assert!(limit > 0);
        Self(Arc::new(Mutex::new(Queue {
            limit,
            active: Vec::new(),
            waiting: VecDeque::new(),
        })))
    }

    #[cfg(test)]
    pub(super) fn spawn<T: Send + 'static>(
        &self,
        run: impl FnOnce(&SyncSender<&'static str>, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Handle<T>> {
        self.spawn_after(None, run)
    }

    pub(super) fn spawn_after<T: Send + 'static>(
        &self,
        dispatch: Dispatch,
        run: impl FnOnce(&SyncSender<&'static str>, &AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Handle<T>> {
        let (tx, events) = mpsc::sync_channel(64);
        let (result, reply) = mpsc::channel();
        let control = Arc::new(Control::default());
        let flag = control.clone();
        let work = Work {
            control: control.clone(),
            run: Box::new(move || {
                if !flag.stop.load(Ordering::Acquire) {
                    let value = dispatch.map_or(Ok(()), |start| start()).and_then(|_| {
                        if flag.stop.load(Ordering::Acquire) {
                            return Err("Stopped".into());
                        }
                        run(&tx, &flag.stop)
                    });
                    let _ = result.send(value.map_err(|e| e.to_string()));
                }
            }),
        };
        let mut queue = self.0.lock().expect("scheduler");
        if queue.active.len() < queue.limit {
            let pool = self.clone();
            let _ = control.started.set(Instant::now());
            thread::Builder::new()
                .name("mOne-worker".into())
                .spawn(move || pool.drain(work))?;
            queue.active.push(control.clone());
        } else {
            queue.waiting.push_back(work);
        }
        Ok(Handle {
            scheduler: self.clone(),
            control,
            events,
            reply: Some(reply),
        })
    }

    fn drain(&self, mut work: Work) {
        loop {
            // A panicking operation disconnects only its own reply channel.
            // No project, adapter or model code runs under the queue mutex.
            let _ = catch_unwind(AssertUnwindSafe(work.run));
            let mut queue = self.0.lock().expect("scheduler");
            let _ = work.control.finished.set(Instant::now());
            queue.active.retain(|c| !Arc::ptr_eq(c, &work.control));
            let Some(next) = queue.waiting.pop_front() else {
                return;
            };
            let _ = next.control.started.set(Instant::now());
            queue.active.push(next.control.clone());
            work = next;
        }
    }

    // Drain the waiting list under the same lock as promotion. Signal every
    // active operation before joining any of them, including paused teams.
    #[cfg(any(windows, test))]
    pub(super) fn cancel_all(&self) {
        let mut queue = self.0.lock().expect("scheduler");
        for c in &queue.active {
            c.stop.store(true, Ordering::Release);
        }
        let waiting = std::mem::take(&mut queue.waiting);
        for w in &waiting {
            w.control.stop.store(true, Ordering::Release);
            let _ = w.control.finished.set(Instant::now());
        }
        drop(queue);
        drop(waiting);
    }
}

impl<T> Handle<T> {
    pub(super) fn queued(&self) -> bool {
        self.control.started.get().is_none() && !self.done()
    }

    /// Position in the live FIFO, counting from one. A promoted turn leaves
    /// the queue under the same lock used for cancellation.
    #[cfg(any(windows, test))]
    pub(super) fn queue_position(&self) -> Option<usize> {
        if !self.queued() {
            return None;
        }
        self.scheduler
            .0
            .lock()
            .expect("scheduler")
            .waiting
            .iter()
            .position(|w| Arc::ptr_eq(&w.control, &self.control))
            .map(|i| i + 1)
    }

    pub(super) fn done(&self) -> bool {
        self.control.finished.get().is_some()
    }

    pub(super) fn stopping(&self) -> bool {
        self.control.stop.load(Ordering::Acquire)
    }

    pub(super) fn elapsed(&self) -> Duration {
        let Some(started) = self.control.started.get() else {
            return Duration::ZERO;
        };
        self.control
            .finished
            .get()
            .copied()
            .unwrap_or_else(Instant::now)
            .duration_since(*started)
    }

    pub(super) fn cancel(&self) {
        let mut queue = self.scheduler.0.lock().expect("scheduler");
        if self.done() {
            return;
        }
        self.control.stop.store(true, Ordering::Release);
        if let Some(i) = queue
            .waiting
            .iter()
            .position(|w| Arc::ptr_eq(&w.control, &self.control))
        {
            let waiting = queue.waiting.remove(i);
            let _ = self.control.finished.set(Instant::now());
            drop(queue);
            drop(waiting);
        }
    }

    pub(super) fn finish(mut self) -> Result<T> {
        let result = self.reply.take().expect("active turn").recv();
        if self.stopping() {
            return Err(tr(
                "Stopped. Review partial edits or discard this turn.",
                "已停止。可以检查已有改动，或放弃本轮。",
            )
            .into());
        }
        Ok(result.map_err(|_| tr("Worker stopped", "任务异常停止"))??)
    }
}

impl<T> Drop for Handle<T> {
    fn drop(&mut self) {
        if let Some(reply) = self.reply.take() {
            self.cancel();
            let _ = reply.recv();
        }
    }
}

#[cfg(test)]
mod tests;
