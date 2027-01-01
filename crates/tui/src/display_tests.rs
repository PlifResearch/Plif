use super::*;

#[test]
fn the_period_follows_the_monitor_rate() {
    assert_eq!(
        period_for(Some(144.0)),
        Duration::from_secs_f64(1.0 / 144.0)
    );
    assert_eq!(
        period_for(Some(59.94)),
        Duration::from_secs_f64(1.0 / 59.94)
    );
}

#[test]
fn unknown_or_absurd_rates_fall_back_to_sixty() {
    let sixty = Duration::from_secs_f64(1.0 / 60.0);
    for rate in [
        None,
        Some(0.0),
        Some(1.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
        Some(5_000.0),
    ] {
        assert_eq!(period_for(rate), sixty, "{rate:?}");
    }
}

#[test]
fn detection_settles_on_a_real_refresh_period() {
    let display = Display::detect();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while display.detecting.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let period = display.period();
    assert!(
        period >= Duration::from_millis(1) && period <= Duration::from_millis(50),
        "{period:?}"
    );
}

#[cfg(windows)]
#[test]
fn windows_truncated_ntsc_rates_are_restored() {
    assert!((platform::exact_rate(59) - 59.94).abs() < 0.01);
    assert!((platform::exact_rate(143) - 143.856).abs() < 0.01);
    assert!((platform::exact_rate(239) - 239.76).abs() < 0.01);
    assert_eq!(platform::exact_rate(60), 60.0);
    assert_eq!(platform::exact_rate(144), 144.0);
    assert_eq!(platform::exact_rate(165), 165.0);
}
