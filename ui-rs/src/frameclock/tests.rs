use super::*;
use std::sync::atomic::AtomicUsize;

#[test]
fn the_period_is_the_displays_from_60_to_240_hz_and_60s_otherwise() {
    let ms = |hz| period(hz).as_secs_f64() * 1000.0;
    assert!((ms(Some(60.0)) - 16.667).abs() < 0.01);
    assert!((ms(Some(144.0)) - 6.944).abs() < 0.01);
    assert!(
        (ms(Some(30.0)) - 16.667).abs() < 0.01,
        "never under 60 a second"
    );
    assert!((ms(Some(500.0)) - 4.167).abs() < 0.01, "never over 240");
    for bad in [
        None,
        Some(0.0),
        Some(-5.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        assert!((ms(bad) - 16.667).abs() < 0.01, "{bad:?}");
    }
}

#[test]
fn a_frame_woken_for_is_posted_when_due_and_slept_again_for_when_moved_later() {
    let t0 = Instant::now();
    let ms = Duration::from_millis;
    assert_eq!(woke(Some(t0), t0), Woke::Post);
    assert_eq!(woke(Some(t0), t0 + ms(3)), Woke::Post, "late: at once");
    assert_eq!(woke(Some(t0 + ms(5)), t0), Woke::Again, "moved later");
    assert_eq!(woke(None, t0), Woke::Again, "none due any more");
}

/// A clock whose frames are counted, each taken at once as a window would.
fn counting(period: Duration) -> (Arc<FrameClock>, Arc<AtomicUsize>) {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    let clock = FrameClock::new(
        period,
        Box::new(move || {
            c.fetch_add(1, Ordering::SeqCst);
            true
        }),
    );
    (Arc::new(clock), n)
}

#[test]
fn each_frame_comes_at_its_time_not_on_the_systems_tick_and_only_the_frames_asked_for() {
    let (clock, n) = counting(Duration::from_millis(16));
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(n.load(Ordering::SeqCst), 0, "none asked for, none posted");
    // Twenty frames 7 ms apart, each asked for once the last came, as the window does.
    let t = Instant::now();
    for k in 1..=20 {
        clock.set_due(Some(Instant::now() + Duration::from_millis(7)));
        while n.load(Ordering::SeqCst) < k {
            assert!(t.elapsed() < Duration::from_secs(2), "frame {k} never came");
            std::thread::yield_now();
        }
        clock.taken();
    }
    let took = t.elapsed();
    // 140 ms at 7 ms; on the 15.6 ms tick it would be over 310.
    assert!(
        took < Duration::from_millis(300),
        "20 frames at 7 ms took {took:?}"
    );
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(n.load(Ordering::SeqCst), 20, "one frame for each asked for");
}

#[test]
fn a_frame_no_longer_due_is_not_posted() {
    let (clock, n) = counting(Duration::from_millis(16));
    clock.set_due(Some(Instant::now() + Duration::from_millis(20)));
    clock.set_due(None);
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(n.load(Ordering::SeqCst), 0);
    clock.set_due(Some(Instant::now() + Duration::from_millis(30)));
    clock.set_due(Some(Instant::now() + Duration::from_millis(150)));
    std::thread::sleep(Duration::from_millis(80));
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "moved later: not at the first time"
    );
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(n.load(Ordering::SeqCst), 1, "at the second");
}

#[test]
fn one_frame_waits_for_the_window_and_a_lost_post_is_tried_again() {
    let (clock, n) = counting(Duration::from_millis(5));
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(n.load(Ordering::SeqCst), 1);
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(n.load(Ordering::SeqCst), 1, "not taken: not posted again");
    drop(clock);

    let tries = Arc::new(AtomicUsize::new(0));
    let t = tries.clone();
    let clock = FrameClock::new(
        Duration::from_millis(5),
        Box::new(move || {
            t.fetch_add(1, Ordering::SeqCst);
            false
        }),
    );
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(150));
    assert!(
        tries.load(Ordering::SeqCst) >= 3,
        "a post that failed is tried again a period on"
    );
}

#[test]
fn a_frame_never_taken_is_taken_as_lost_after_a_while_and_the_frames_go_on() {
    let t0 = Instant::now();
    assert!(may_post(false, None, t0));
    assert!(may_post(false, Some(t0), t0), "the last was taken");
    assert!(
        !may_post(true, Some(t0), t0 + Duration::from_millis(30)),
        "still waiting"
    );
    assert!(may_post(true, Some(t0), t0 + LOST_AFTER), "lost");
    let (clock, n) = counting(Duration::from_millis(5));
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(n.load(Ordering::SeqCst), 1);
    // Lost: posted again by the watch, and a frame asked for after it comes too.
    std::thread::sleep(LOST_AFTER);
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(60));
    assert!(n.load(Ordering::SeqCst) >= 2, "the frames go on");
}

#[test]
fn a_frame_lost_on_the_way_is_posted_again_without_being_asked() {
    let (clock, n) = counting(Duration::from_millis(5));
    clock.set_due(Some(Instant::now()));
    std::thread::sleep(Duration::from_millis(40));
    assert_eq!(n.load(Ordering::SeqCst), 1);
    // Never taken, nothing asked again: posted once more after LOST_AFTER.
    std::thread::sleep(LOST_AFTER + Duration::from_millis(150));
    assert!(n.load(Ordering::SeqCst) >= 2, "posted again");
    // Taken, and nothing more asked for: the watchdog goes with it.
    clock.taken();
    clock.set_due(None);
    let seen = n.load(Ordering::SeqCst);
    std::thread::sleep(LOST_AFTER + Duration::from_millis(150));
    assert_eq!(n.load(Ordering::SeqCst), seen, "no frame without one due");
}

#[test]
fn dropping_the_clock_ends_its_thread() {
    let (clock, _) = counting(Duration::from_millis(5));
    clock.set_due(Some(Instant::now() + Duration::from_millis(10)));
    let t = Instant::now();
    drop(clock);
    assert!(t.elapsed() < Duration::from_millis(200));
}
