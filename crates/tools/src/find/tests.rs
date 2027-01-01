use super::*;

fn context(dir: &tempfile::TempDir) -> FileContext {
    FileContext::new(dir.path().into(), false)
}

fn find(ctx: &FileContext, cache: &Cache, request: serde_json::Value) -> String {
    let result = run(
        ctx,
        serde_json::from_value(request).unwrap(),
        cache,
        &CancellationToken::new(),
    );
    assert!(!result.is_error, "{}", result.text());
    result.text()
}

#[test]
fn locations_keep_drive_letters_and_clip_to_file_edges() {
    assert_eq!(
        location(r"C:\src\main.rs:21:9"),
        (r"C:\src\main.rs", Some(21))
    );
    assert_eq!(location("foo.rs:3"), ("foo.rs", Some(3)));
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(&dir);
    let cache = Cache::default();
    let code = (1..=50).map(|n| format!("row {n}\r\n")).collect::<String>();
    fs::write(ctx.cwd.join("main.rs"), code).unwrap();
    let middle = find(&ctx, &cache, json!({"path":"main.rs:21:4"}));
    assert_eq!(middle.lines().count(), 22);
    assert!(middle.contains(">   21 | row 21"));
    assert!(middle.contains("11 | row 11"));
    assert!(middle.contains("31 | row 31"));
    let end = find(&ctx, &cache, json!({"path":"main.rs","line":50}));
    assert_eq!(end.lines().count(), 12);
    assert!(
        cache
            .get(&ctx.cwd, false, &CancellationToken::new())
            .is_ok()
    );
}

#[test]
fn function_context_omits_the_middle_without_losing_the_focus() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(&dir);
    let cache = Cache::default();
    let mut code = String::from("fn parse() {\n");
    for n in 2..=60 {
        code.push_str(&format!("    let n = {n}; // }}\n"));
    }
    code.push_str("}\nfn unrelated() {}\n");
    fs::write(ctx.cwd.join("parser.rs"), code).unwrap();
    let snippet = find(
        &ctx,
        &cache,
        json!({"path":"parser.rs","symbol":"parse","text":"n = 31;"}),
    );
    assert!(snippet.contains("parse (lines 1-61)"));
    assert!(snippet.contains(">   31 |"));
    for n in 1..=62 {
        let present = n <= 10 || (28..=34).contains(&n) || (52..=61).contains(&n);
        assert_eq!(snippet.contains(&format!("{n:5} |")), present, "{snippet}");
    }
    assert_eq!(snippet.matches('…').count(), 2);
    let edge = find(
        &ctx,
        &cache,
        json!({"path":"parser.rs","symbol":"parse","line":9}),
    );
    assert_eq!(edge.matches(" 10 |").count(), 1);
    let short = find(&ctx, &cache, json!({"symbol":"unrelated"}));
    assert!(short.contains("62 | fn unrelated()"));
    assert!(!short.contains("fn parse"));
}

#[test]
fn real_grammars_find_functions_and_methods() {
    for (name, source) in [
        ("a.rs", "fn work() {}"),
        ("a.py", "def work():\n    return 1"),
        ("a.js", "const work = () => 1;"),
        ("a.ts", "function work(): number { return 1; }"),
        ("a.tsx", "const work = () => <div/>;"),
        ("a.go", "package p\nfunc work() {}"),
        ("a.java", "class A { void work() {} }"),
        ("a.c", "int work(void) { return 1; }"),
        ("a.cpp", "int A::work() { return 1; }"),
        ("a.cs", "class A { public int work() => 1; }"),
    ] {
        let path = Path::new(name);
        let input = Input {
            symbol: Some("work".into()),
            ..Default::default()
        };
        let snippet = excerpt(
            path,
            name,
            source.as_bytes(),
            &input,
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(snippet.is_some(), "{name}");
    }
}

#[test]
fn index_obeys_ignores_and_refreshes_and_reads_fresh_code() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(&dir);
    let cache = Cache::default();
    fs::write(ctx.cwd.join(".gitignore"), "skip.rs\n").unwrap();
    fs::write(ctx.cwd.join("skip.rs"), "fn test() {}").unwrap();
    fs::write(ctx.cwd.join("lib.rs"), "fn work() { /*old*/ }").unwrap();
    let names = find(&ctx, &cache, json!({"name":".RS"}));
    assert_eq!(names, "lib.rs");
    let query = json!({"symbol":"work"});
    assert!(find(&ctx, &cache, query.clone()).contains("old"));
    fs::write(ctx.cwd.join("lib.rs"), "fn work() { /*new*/ }").unwrap();
    assert!(find(&ctx, &cache, query).contains("new"));
    fs::write(ctx.cwd.join("more.rs"), "fn other() {}").unwrap();
    assert!(find(&ctx, &cache, json!({"name":"more","refresh":true})).contains("more.rs"));
}

#[test]
fn invalid_inputs_fail_without_panics() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = context(&dir);
    fs::write(ctx.cwd.join("file"), "only one line").unwrap();
    for args in [
        json!({}),
        json!({"path":"file:0"}),
        json!({"path":"file:33"}),
        json!({"path":"file:1","line":2}),
        json!({"line":1}),
        json!({"name":""}),
    ] {
        let result = run(
            &ctx,
            serde_json::from_value(args).unwrap(),
            &Cache::default(),
            &CancellationToken::new(),
        );
        assert!(result.is_error, "{}", result.text());
    }
}
