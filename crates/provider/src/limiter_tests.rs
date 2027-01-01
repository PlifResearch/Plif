use super::*;

const SECOND: Duration = Duration::from_secs(1);

fn started(pace: &mut Pace, count: usize, now: Instant) {
    for _ in 0..count {
        assert_eq!(pace.admit(true, now), Admission::Now);
    }
}

#[test]
fn nothing_is_held_back_until_the_provider_refuses() {
    let mut pace = Pace::default();
    started(&mut pace, 40, Instant::now());
    assert_eq!(pace.running, 40);
}

#[test]
fn a_refusal_closes_the_door_and_keeps_only_what_was_accepted() {
    let now = Instant::now();
    let mut pace = Pace::default();
    started(&mut pace, 3, now);
    pace.refused(now, now, SECOND * 10);
    pace.running -= 1;
    assert_eq!(pace.allowed, Some(2));
    assert_eq!(pace.admit(false, now), Admission::WhenFreed);
    pace.running = 0;
    assert_eq!(pace.admit(false, now), Admission::At(now + SECOND * 10));
    assert_eq!(pace.admit(false, now + SECOND * 10), Admission::Now);
    assert_eq!(
        pace.admit(false, now + SECOND * 10),
        Admission::At(now + SECOND * 10 + SMALLEST_GAP)
    );
}

#[test]
fn refusals_bring_it_down_to_one_and_never_to_none() {
    let mut now = Instant::now();
    let mut pace = Pace::default();
    started(&mut pace, 1, now);
    for _ in 0..12 {
        pace.refused(now, now, SECOND);
        now += SECOND * 60;
    }
    assert_eq!(pace.allowed, Some(1));
    assert_eq!(pace.gap, LARGEST_GAP);
    pace.running = 0;
    assert_eq!(pace.admit(true, now), Admission::Now);
}

#[test]
fn requests_refused_in_one_burst_widen_the_gap_once() {
    let now = Instant::now();
    let mut pace = Pace::default();
    started(&mut pace, 4, now);
    let later = now + SECOND;
    for _ in 0..4 {
        pace.refused(now, later, SECOND);
        pace.running -= 1;
    }
    assert_eq!(pace.gap, SMALLEST_GAP);
    assert_eq!(pace.allowed, Some(1));
}

#[test]
fn steady_answers_open_the_door_again() {
    let now = Instant::now();
    let mut pace = Pace::default();
    started(&mut pace, 1, now);
    pace.refused(now, now, SECOND);
    for _ in 0..STEADY_ANSWERS {
        pace.accepted();
    }
    assert_eq!(pace.allowed, Some(2));
    for _ in 0..STEADY_ANSWERS * FORGET_ABOVE {
        pace.accepted();
    }
    assert_eq!(pace.allowed, None);
    assert_eq!(pace.gap, Duration::ZERO);
}

#[tokio::test]
async fn the_main_conversation_goes_before_the_agents() {
    let limiter = Arc::new(Limiter::default());
    limiter.pace().allowed = Some(1);
    let cancel = CancellationToken::new();
    let first = limiter
        .enter(true, &AtomicBool::new(false), &cancel)
        .await
        .unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut waiting = Vec::new();
    for (name, background) in [("agent", true), ("main", false)] {
        let (limiter, order, cancel) = (limiter.clone(), order.clone(), cancel.clone());
        waiting.push(tokio::spawn(async move {
            let held = AtomicBool::new(false);
            let pass = limiter.enter(background, &held, &cancel).await.unwrap();
            assert!(!held.load(Ordering::Relaxed));
            order.lock().unwrap().push(name);
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(pass);
        }));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    drop(first);
    for task in waiting {
        task.await.unwrap();
    }
    assert_eq!(*order.lock().unwrap(), ["main", "agent"]);
    assert_eq!(limiter.pace().running, 0);
    assert_eq!(limiter.pace().waiting_in_front, 0);
}

#[tokio::test]
async fn waiting_shows_as_held_and_ends_when_cancelled() {
    let limiter = Arc::new(Limiter::default());
    limiter.pace().closed_until = Some(Instant::now() + SECOND * 60);
    let cancel = CancellationToken::new();
    let held = Arc::new(AtomicBool::new(false));
    let waiting = tokio::spawn({
        let (limiter, held, cancel) = (limiter.clone(), held.clone(), cancel.clone());
        async move { limiter.enter(false, &held, &cancel).await.is_none() }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(held.load(Ordering::Relaxed));
    cancel.cancel();
    assert!(waiting.await.unwrap());
    assert!(!held.load(Ordering::Relaxed));
    assert_eq!(limiter.pace().running, 0);
    assert_eq!(limiter.pace().waiting_in_front, 0);
}

#[test]
fn one_account_has_one_limiter_and_another_key_has_its_own() {
    let first = Limiter::shared("https://limits.example/v1", "key-a");
    assert!(Arc::ptr_eq(
        &first,
        &Limiter::shared("https://limits.example/v1/", "key-a")
    ));
    for (url, key) in [
        ("https://limits.example/v1", "key-b"),
        ("https://other.example/v1", "key-a"),
    ] {
        assert!(!Arc::ptr_eq(&first, &Limiter::shared(url, key)));
    }
}
