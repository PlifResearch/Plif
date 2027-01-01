use crossterm::event::KeyModifiers;

use super::*;

fn press(setup: &mut Setup, code: KeyCode) -> Outcome {
    setup.key(&KeyEvent::new(code, KeyModifiers::NONE))
}

fn screen(setup: &Setup) -> String {
    let frame = setup.frame(80, 30, Style::default());
    let text: Vec<String> = frame.lines.iter().map(Line::text).collect();
    text.join("\n")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn at_deepseek_key() -> Setup {
    let mut setup = Setup::new(None, "the test store", false);
    assert_eq!(press(&mut setup, KeyCode::Enter), Outcome::Stay);
    press(&mut setup, KeyCode::Down);
    assert!(matches!(
        press(&mut setup, KeyCode::Enter),
        Outcome::Lookup(_)
    ));
    setup
}

#[test]
fn deepseek_picks_a_model_then_checks_the_key() {
    let mut setup = at_deepseek_key();
    assert!(screen(&setup).contains("Set up Plif 3/3"));
    assert_eq!(press(&mut setup, KeyCode::Enter), Outcome::Stay);
    assert!(screen(&setup).contains("Paste the API key first."));

    setup.paste("  sk-key-123456\n");
    let Outcome::Check { id, base_url, key } = press(&mut setup, KeyCode::Enter) else {
        panic!("the key should be checked");
    };
    assert_eq!(base_url, "https://api.deepseek.com");
    assert_eq!(key, "sk-key-123456");
    assert!(setup.is_busy());

    let models = vec!["deepseek-flash".to_owned(), "deepseek-v4-pro".to_owned()];
    let Outcome::Finish {
        config,
        new_key,
        note,
    } = setup.checked(id, Ok(KeyCheck::Accepted(models)))
    else {
        panic!("the setup should finish");
    };
    assert_eq!(config.model, "deepseek-v4-pro");
    assert_eq!(new_key.as_deref(), Some("sk-key-123456"));
    assert_eq!(note, None);
}

#[test]
fn a_rejected_key_stays_on_the_key_step() {
    let mut setup = at_deepseek_key();
    setup.paste("sk-bad-key");
    let Outcome::Check { id, .. } = press(&mut setup, KeyCode::Enter) else {
        panic!("the key should be checked");
    };
    let outcome = setup.checked(
        id,
        Err(ProviderError::Unauthorized("invalid key".to_owned())),
    );
    assert_eq!(outcome, Outcome::Stay);
    assert!(screen(&setup).contains("The API key was rejected: invalid key"));
}

#[test]
fn an_unreachable_provider_can_be_skipped_with_a_second_enter() {
    let mut setup = at_deepseek_key();
    setup.paste("sk-offline-key");
    let Outcome::Check { id, .. } = press(&mut setup, KeyCode::Enter) else {
        panic!("the key should be checked");
    };
    setup.checked(id, Err(ProviderError::Unreachable("no route".to_owned())));
    assert!(screen(&setup).contains("Press Enter again to continue"));
    let Outcome::Finish { new_key, note, .. } = press(&mut setup, KeyCode::Enter) else {
        panic!("the second enter should accept the key");
    };
    assert_eq!(new_key.as_deref(), Some("sk-offline-key"));
    assert!(note.is_some());
}

#[test]
fn an_escaped_check_ignores_its_late_answer() {
    let mut setup = at_deepseek_key();
    setup.paste("sk-slow-key");
    let Outcome::Check { id, .. } = press(&mut setup, KeyCode::Enter) else {
        panic!("the key should be checked");
    };
    press(&mut setup, KeyCode::Esc);
    assert!(!setup.is_busy());
    assert_eq!(
        setup.checked(id, Ok(KeyCheck::Accepted(Vec::new()))),
        Outcome::Stay
    );
    assert_eq!(press(&mut setup, KeyCode::Esc), Outcome::Stay);
    assert!(screen(&setup).contains("Which model"));
}

#[test]
fn a_saved_key_is_kept_by_pressing_enter() {
    let existing = Config {
        provider: ProviderKind::OpenaiCompatible,
        model: "beta".to_owned(),
        base_url: Some("https://example.com/v1".to_owned()),
        ..Config::default()
    };
    let mut setup = Setup::new(Some(existing), "the test store", true);
    assert!(screen(&setup).contains("› OpenAI-compatible"));
    press(&mut setup, KeyCode::Enter);
    let Outcome::Lookup(config) = press(&mut setup, KeyCode::Enter) else {
        panic!("the key should be looked up");
    };
    assert_eq!(config.key_account(), "openai-compatible@example.com");
    setup.key_found(Ok(Some(ApiKey {
        value: "saved-key".to_owned(),
        source: KeySource::Keychain,
    })));
    assert!(screen(&setup).contains("already saved in the test store"));
    let Outcome::Check { id, key, .. } = press(&mut setup, KeyCode::Enter) else {
        panic!("the saved key should be checked");
    };
    assert_eq!(key, "saved-key");
    setup.checked(
        id,
        Ok(KeyCheck::Accepted(vec![
            "alpha".to_owned(),
            "beta".to_owned(),
        ])),
    );
    let Outcome::Finish {
        config, new_key, ..
    } = press(&mut setup, KeyCode::Enter)
    else {
        panic!("the setup should finish");
    };
    assert_eq!(config.model, "beta");
    assert_eq!(new_key, None);
}

#[test]
fn escape_goes_back_and_cancels_only_when_there_is_a_chat_to_return_to() {
    let mut first_run = Setup::new(None, "the test store", false);
    assert_eq!(press(&mut first_run, KeyCode::Esc), Outcome::Stay);
    let mut from_chat = Setup::new(Some(Config::default()), "the test store", true);
    assert_eq!(press(&mut from_chat, KeyCode::Esc), Outcome::Cancel);
}

#[test]
fn urls_are_cleaned_up() {
    assert_eq!(
        normalize_url("openrouter.ai/api/v1/").as_deref(),
        Ok("https://openrouter.ai/api/v1")
    );
    assert_eq!(
        normalize_url("http://localhost:1234/v1/chat/completions").as_deref(),
        Ok("http://localhost:1234/v1")
    );
    assert!(normalize_url("ftp://example.com").is_err());
    assert!(normalize_url("").is_err());
    assert!(normalize_url("https://").is_err());
}

#[test]
fn every_step_fits_every_window() {
    let provider = Setup::new(None, "the Windows Credential Manager", false);
    let mut key = at_deepseek_key();
    key.paste("sk-1234567890abcd");
    key.fail("The key was rejected by the provider, paste another one.");
    for width in (20..=120).step_by(7) {
        for height in 6..=40 {
            for setup in [&provider, &key] {
                let frame = setup.frame(width, height, Style::default());
                let size = format!("{width}x{height}");
                assert_eq!(frame.lines.len(), height, "{size}");
                assert!(
                    frame.lines.iter().all(|line| line.width() <= width),
                    "{size}"
                );
                assert!(
                    frame
                        .cursor
                        .is_none_or(|(row, column)| row < height && column < width),
                    "{size}"
                );
                let logo_rows = frame
                    .lines
                    .iter()
                    .filter(|line| line.text().contains('█'))
                    .count();
                assert_eq!(logo_rows, 0, "{size}");
            }
        }
    }
}
