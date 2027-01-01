use std::collections::HashSet;

use clap::CommandFactory;

use super::*;

#[test]
fn the_guides_only_name_flags_that_exist() {
    let mut program = Cli::command();
    program.build();
    let known: HashSet<String> = std::iter::once(&program)
        .chain(program.get_subcommands())
        .flat_map(|command| command.get_arguments())
        .flat_map(|flag| {
            let long = flag.get_long().map(|name| format!("--{name}"));
            let short = flag.get_short().map(|name| format!("-{name}"));
            long.into_iter().chain(short)
        })
        .collect();
    let mut named = 0;
    for topic in ["cli", "exec", "acp", "troubleshooting"] {
        let guide = plif_core::help::topic(topic).unwrap();
        for code in guide.split('`').skip(1).step_by(2) {
            let ours = code.starts_with("plif") || code.starts_with('-');
            for flag in code
                .split_whitespace()
                .filter(|word| ours && word.starts_with('-'))
            {
                if flag != "-" {
                    assert!(known.contains(flag), "{topic}: {flag}");
                    named += 1;
                }
            }
        }
    }
    assert!(named > 8, "{named}");
}
