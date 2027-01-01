use super::*;

const FRAME: Duration = Duration::from_micros(8_333);

fn simulate(arrival_per_second: f64, total: usize, seconds: f64) -> (Vec<usize>, usize) {
    let mut pacer = Pacer::default();
    let mut arrived = 0.0;
    let mut revealed = 0;
    let mut trail = Vec::new();
    let frames = (seconds / FRAME.as_secs_f64()) as usize;
    for _ in 0..frames {
        arrived = (arrived + arrival_per_second * FRAME.as_secs_f64()).min(total as f64);
        let available = arrived as usize;
        revealed += pacer.step(available - revealed, FRAME);
        trail.push(available - revealed);
    }
    (trail, revealed)
}

#[test]
fn a_slow_model_is_followed_closely() {
    let (trail, revealed) = simulate(80.0, 400, 6.0);
    assert_eq!(revealed, 400);
    assert!(
        trail.iter().all(|&behind| behind <= 25),
        "max lag {:?}",
        trail.iter().max()
    );
}

#[test]
fn a_very_fast_model_is_shown_at_reading_speed() {
    let (trail, _) = simulate(5_000.0, 1_500, 1.0);
    let after_half_second = trail[59];
    assert!(
        after_half_second > 1_000,
        "{after_half_second} characters were still waiting"
    );
}

#[test]
fn huge_answers_catch_up_within_a_few_seconds() {
    let (_, revealed) = simulate(100_000.0, 20_000, 3.5);
    assert!(
        20_000 - revealed < 125,
        "{} characters still waiting",
        20_000 - revealed
    );
}

#[test]
fn a_long_pause_does_not_dump_everything_at_once() {
    let mut pacer = Pacer::default();
    let shown = pacer.step(1_000, Duration::from_secs(5));
    assert!(shown <= 25, "{shown}");
}
