use super::*;

fn open(query: &str) -> Popup {
    let mut popup = Popup::default();
    popup.sync(Some(query.to_owned()));
    popup
}

#[test]
fn only_single_words_are_commands() {
    assert!(is_command("/model"));
    assert!(is_command("/unknown"));
    assert!(!is_command("/"));
    assert!(!is_command("/usr/bin"));
    assert!(!is_command("model"));
}

#[test]
fn the_popup_filters_wraps_and_resets_with_the_query() {
    let mut popup = open("/");
    assert_eq!(popup.lines(20, 60).len(), COMMANDS.len());
    popup.previous();
    assert_eq!(popup.selected().unwrap().name, "/exit");
    popup.next();
    assert_eq!(popup.selected().unwrap().name, "/help");
    popup.sync(Some("/mo".to_owned()));
    assert_eq!(popup.selected().unwrap().action, Action::Model);
    popup.sync(Some("/x".to_owned()));
    assert!(!popup.is_open());
}

#[test]
fn a_dismissed_popup_stays_closed_until_the_text_changes() {
    let mut popup = open("/c");
    popup.dismiss();
    assert!(!popup.is_open());
    popup.sync(Some("/c".to_owned()));
    assert!(!popup.is_open());
    popup.sync(Some("/cl".to_owned()));
    assert_eq!(popup.selected().unwrap().name, "/clear");
}

#[test]
fn a_short_popup_keeps_the_selected_command_in_sight() {
    let mut popup = open("/");
    popup.previous();
    let lines = popup.lines(2, 60);
    assert_eq!(lines.len(), 2);
    assert!(lines[1].text().starts_with("› /exit"));
    assert!(popup.lines(0, 60).is_empty());
}

#[test]
fn the_guides_only_name_commands_that_exist() {
    let mut named = 0;
    for (topic, _) in plif_core::help::topics() {
        let guide = plif_core::help::topic(topic).unwrap();
        for rest in guide.split("`/").skip(1) {
            let name: String = rest.chars().take_while(char::is_ascii_alphabetic).collect();
            if name.is_empty() || rest[name.len()..].starts_with('/') {
                continue;
            }
            assert!(find(&format!("/{name}")).is_some(), "{topic}: /{name}");
            named += 1;
        }
    }
    assert!(named > 30, "{named}");
    let cli = plif_core::help::topic("cli").unwrap();
    for command in &COMMANDS {
        assert!(
            cli.contains(&format!("| `{}", command.name)),
            "{}",
            command.name
        );
    }
}

#[test]
fn help_lists_every_command_at_any_width() {
    for width in [100, 60, 30, 12] {
        let lines = help_lines(width);
        for command in &COMMANDS {
            assert!(
                lines.iter().any(|line| line.text().contains(command.name)),
                "{} at {width}",
                command.name
            );
        }
        let shown: String = lines.iter().map(|line| line.text() + " ").collect();
        for (topic, _) in plif_core::help::topics().filter(|_| width >= 60) {
            assert!(shown.contains(topic), "{topic} at {width}");
        }
        if width >= 30 {
            assert!(lines.iter().all(|line| line.width() <= width), "{width}");
        }
    }
}
