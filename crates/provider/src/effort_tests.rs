use super::*;

fn config(effort: Option<&str>, strongest: Option<&str>) -> ProviderConfig {
    ProviderConfig {
        base_url: "https://example.org".to_owned(),
        api_key: "secret".to_owned(),
        model: "model".to_owned(),
        reasoning_effort: effort.map(str::to_owned),
        strongest_effort: strongest.map(str::to_owned),
        max_output_tokens: None,
    }
}

fn refusal(status: u16, message: &str) -> ProviderError {
    ProviderError::Rejected {
        status,
        message: message.to_owned(),
    }
}

#[test]
fn plif_becomes_the_strongest_effort_and_the_other_levels_go_as_they_are() {
    let strongest = Strongest::default();
    for spelled in ["plif", "Plif", " PLIF "] {
        assert_eq!(
            strongest.effort(&config(Some(spelled), None)),
            Some("max"),
            "{spelled:?}"
        );
    }
    assert_eq!(
        strongest.effort(&config(Some("plif"), Some("xhigh"))),
        Some("xhigh")
    );
    assert_eq!(
        strongest.effort(&config(Some("plif"), Some("plif"))),
        Some("max")
    );
    assert_eq!(
        strongest.effort(&config(Some("high"), Some("max"))),
        Some("high")
    );
    assert_eq!(strongest.effort(&config(None, Some("max"))), None);
}

#[test]
fn a_provider_that_refuses_the_value_gets_the_next_one_down() {
    let strongest = Strongest::default();
    let plif = config(Some("plif"), None);
    let refused = refusal(
        400,
        "Invalid value: 'max'. Supported: low, high (reasoning_effort)",
    );
    for next in [Some("xhigh"), Some("high"), None] {
        let sent = strongest.effort(&plif);
        assert!(strongest.steps_down(&plif, sent, &refused), "{sent:?}");
        assert_eq!(strongest.effort(&plif), next);
    }
    assert!(!strongest.steps_down(&plif, None, &refused));
}

#[test]
fn other_refusals_and_values_the_user_chose_are_left_alone() {
    let strongest = Strongest::default();
    let plif = config(Some("plif"), None);
    for error in [
        refusal(400, "messages must not be empty"),
        refusal(404, "no such model with reasoning"),
        ProviderError::Unauthorized("reasoning_effort".to_owned()),
    ] {
        assert!(!strongest.steps_down(&plif, Some("max"), &error), "{error}");
    }
    let refused = refusal(400, "unknown reasoning_effort");
    for chosen in [
        config(Some("plif"), Some("ultra")),
        config(Some("ultra"), None),
    ] {
        assert!(!strongest.steps_down(&chosen, Some("ultra"), &refused));
    }
    assert_eq!(strongest.effort(&plif), Some("max"));
}
