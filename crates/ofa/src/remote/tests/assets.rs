use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(relative)).unwrap()
}

#[test]
fn the_page_loads_only_its_own_files_and_has_no_inline_script() {
    let html = read("assets/remote/index.html");
    assert!(html.contains(r#"<script src="/app.js"></script>"#));
    assert!(html.contains(r#"<script src="/vendor/xterm.js"></script>"#));
    assert!(html.contains(r#"<script src="/tasks.js"></script>"#));
    assert!(html.contains(r#"<link rel="stylesheet" href="/tasks.css">"#));
    assert!(
        html.find("/app.js").unwrap() < html.find("/tasks.js").unwrap(),
        "tasks.js borrows from app.js, so it loads after it"
    );
    assert_eq!(
        html.matches("<script").count(),
        html.matches("<script src=\"/").count(),
        "no inline script"
    );
    assert!(!html.contains(" onclick=") && !html.contains(" style="));
    let reaches_out = html
        .split(['"', '\''])
        .find(|part| part.starts_with("http"));
    assert_eq!(reaches_out, None, "the page reaches for another origin");
}

#[test]
fn the_scripts_never_turn_text_into_html_or_code() {
    for script in ["assets/remote/app.js", "assets/remote/tasks.js"] {
        let js = read(script);
        for forbidden in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "eval(",
            "new Function",
            "document.write",
            "setTimeout(\"",
            "setAttribute(\"style\"",
        ] {
            assert!(!js.contains(forbidden), "{script}: {forbidden}");
        }
        assert!(js.contains("textContent"), "{script}");
    }
    assert!(read("assets/remote/app.js").contains("X-OFA-Remote"));
}

#[test]
fn the_task_hub_is_served_and_sends_the_terminal_key() {
    for path in ["/tasks.js", "/tasks.css"] {
        assert!(crate::remote::assets_has(path), "{path}");
    }
    let app = read("assets/remote/app.js");
    // Every /api/tasks route passes the terminal gate, so the page sends
    // the terminal's secret key with it.
    assert!(app.contains(r#"path.startsWith("/api/tasks")"#));
    let js = read("assets/remote/tasks.js");
    assert!(
        js.contains("document.hidden"),
        "polling pauses on a hidden page"
    );
    assert!(js.contains("limits_changed"));
    let css = read("assets/remote/tasks.css");
    assert!(css.contains("@media (min-width: 720px)"));
}

#[test]
fn the_manifest_is_json_and_names_icons_the_server_has() {
    let manifest: serde_json::Value =
        serde_json::from_str(&read("assets/remote/manifest.webmanifest")).unwrap();
    assert_eq!(manifest["display"], "standalone");
    for icon in manifest["icons"].as_array().unwrap() {
        let path = icon["src"].as_str().unwrap();
        assert!(crate::remote::assets_has(path), "{path}");
    }
    let css = read("assets/remote/app.css");
    assert!(css.contains("prefers-color-scheme: dark"));
}
