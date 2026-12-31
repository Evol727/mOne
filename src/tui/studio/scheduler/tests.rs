use super::*;
use std::sync::mpsc::Sender;

const WAIT: Duration = Duration::from_secs(10);

fn hold(pool: &Scheduler) -> (Handle<()>, Sender<()>) {
    let (release, gate) = mpsc::channel();
    let job = pool
        .spawn(move |_, _| {
            gate.recv_timeout(WAIT)?;
            Ok(())
        })
        .unwrap();
    (job, release)
}

#[test]
fn fifo_skips_cancelled_and_dropped_turns_without_waiting_for_poll() {
    let pool = Scheduler::new(1);
    let (first, release) = hold(&pool);
    let (started, observed) = mpsc::channel();
    let submit = |id| {
        let started = started.clone();
        pool.spawn(move |_, _| {
            started.send(id)?;
            Ok(id)
        })
        .unwrap()
    };
    let second = submit(2);
    let third = submit(3);
    let fourth = submit(4);
    let fifth = submit(5);
    assert!(second.queued() && fifth.queued());
    assert_eq!(first.queue_position(), None);
    assert_eq!(second.queue_position(), Some(1));
    assert_eq!(fifth.queue_position(), Some(4));
    assert_eq!(second.elapsed(), Duration::ZERO);
    third.cancel();
    drop(fourth);
    assert!(third.done() && third.stopping());
    assert_eq!(third.queue_position(), None);
    assert_eq!(fifth.queue_position(), Some(2));
    assert!(third.finish().is_err());
    assert!(observed.try_recv().is_err());
    release.send(()).unwrap();
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), 2);
    assert_eq!(observed.recv_timeout(WAIT).unwrap(), 5);
    first.finish().unwrap();
    assert_eq!(second.finish().unwrap(), 2);
    assert_eq!(fifth.finish().unwrap(), 5);
    assert!(observed.try_recv().is_err());
}

#[test]
fn cancel_all_clears_pending_work_and_releases_slots_for_local_checks() {
    let pool = Scheduler::new(2);
    let (a, unblock_a) = hold(&pool);
    let (b, unblock_b) = hold(&pool);
    let (tx, rx) = mpsc::channel();
    let c = pool
        .spawn(move |_, _| {
            tx.send(())?;
            Ok(())
        })
        .unwrap();
    assert!(c.queued());
    pool.cancel_all();
    assert!(a.stopping() && b.stopping() && c.stopping());
    assert!(c.done());
    let _ = unblock_a.send(());
    let _ = unblock_b.send(());
    for handle in [a, b, c] {
        assert!(handle.finish().is_err());
    }
    assert_eq!(pool.spawn(|_, _| Ok(42)).unwrap().finish().unwrap(), 42);
    assert!(rx.try_recv().is_err());
}

#[test]
fn worker_failure_does_not_strand_the_next_turn_or_share_progress() {
    let pool = Scheduler::new(1);
    let (first, release) = hold(&pool);
    let failure: Handle<()> = pool
        .spawn(|tx, _| {
            tx.try_send("first event").unwrap();
            panic!("fixture worker")
        })
        .unwrap();
    let (sent, ack) = mpsc::channel();
    let next = pool
        .spawn(move |tx, _| {
            tx.try_send("next event").unwrap();
            sent.send(())?;
            Ok("ok")
        })
        .unwrap();
    release.send(()).unwrap();
    ack.recv_timeout(WAIT).unwrap();
    assert_eq!(
        failure.events.try_iter().collect::<Vec<_>>(),
        ["first event"]
    );
    assert!(failure.finish().is_err());
    assert_eq!(next.events.recv_timeout(WAIT).unwrap(), "next event");
    assert_eq!(next.finish().unwrap(), "ok");
    first.finish().unwrap();
}

#[test]
fn late_stop_does_not_reclassify_a_finished_turn() {
    let pool = Scheduler::new(1);
    let first = pool.spawn(|_, _| Ok(7)).unwrap();
    let second = pool.spawn(|_, _| Ok(8)).unwrap();
    assert_eq!(second.finish().unwrap(), 8);
    assert!(first.done());
    let elapsed = first.elapsed();
    first.cancel();
    assert!(!first.stopping());
    assert_eq!(elapsed, first.elapsed());
    assert_eq!(first.finish().unwrap(), 7);
}
