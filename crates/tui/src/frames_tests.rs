use super::*;

const PERIOD: Duration = Duration::from_nanos(6_944_444);

#[tokio::test]
async fn ticks_land_on_their_deadline_even_on_windows_timers() {
    let mut clock = FrameClock::start().unwrap();
    let mut lateness = Vec::new();
    let mut deadline = Instant::now() + PERIOD;
    for _ in 0..60 {
        clock.wake_at(deadline);
        assert!(clock.is_waiting());
        clock.tick().await;
        let woke = Instant::now();
        assert!(woke >= deadline);
        lateness.push(woke - deadline);
        deadline += PERIOD;
    }
    lateness.sort();
    let median = lateness[lateness.len() / 2];
    assert!(
        median < Duration::from_millis(5),
        "median lateness {median:?}"
    );
}

#[tokio::test]
async fn a_second_request_waits_for_the_first_tick() {
    let mut clock = FrameClock::start().unwrap();
    let soon = Instant::now() + Duration::from_millis(2);
    clock.wake_at(soon);
    clock.wake_at(soon + Duration::from_secs(60));
    clock.tick().await;
    assert!(!clock.is_waiting());
    assert!(Instant::now() < soon + Duration::from_secs(1));
}

#[test]
fn frames_follow_the_refresh_period() {
    let mut cadence = Cadence::default();
    assert_eq!(cadence.next_slot(PERIOD), None);
    let start = Instant::now();
    cadence.record(start, Duration::from_micros(300), PERIOD);
    assert_eq!(cadence.next_slot(PERIOD), Some(start + PERIOD));
}

#[test]
fn late_frames_do_not_push_the_grid() {
    let mut cadence = Cadence::default();
    let start = Instant::now();
    let late = Duration::from_micros(600);
    cadence.record(start, Duration::from_micros(300), PERIOD);
    for index in 1..=100 {
        let slot = cadence.next_slot(PERIOD).unwrap();
        assert_eq!(slot, start + PERIOD * index);
        cadence.record(slot + late, Duration::from_micros(300), PERIOD);
    }
}

#[test]
fn an_idle_pause_starts_a_new_grid() {
    let mut cadence = Cadence::default();
    let start = Instant::now();
    cadence.record(start, Duration::from_micros(300), PERIOD);
    let resumed = start + PERIOD * 40;
    cadence.record(resumed, Duration::from_micros(300), PERIOD);
    assert_eq!(cadence.next_slot(PERIOD), Some(resumed + PERIOD));
}

#[test]
fn slow_frames_drop_to_half_rate_and_recover() {
    let mut cadence = Cadence::default();
    let start = Instant::now();
    for _ in 0..10 {
        cadence.record(start, PERIOD.mul_f64(0.8), PERIOD);
    }
    assert_eq!(cadence.interval(PERIOD), PERIOD * 2);
    for _ in 0..30 {
        cadence.record(start, Duration::from_micros(200), PERIOD);
    }
    assert_eq!(cadence.interval(PERIOD), PERIOD);
}
