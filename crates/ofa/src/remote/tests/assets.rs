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
fn the_script_never_turns_text_into_html_or_code() {
    let js = read("assets/remote/app.js");
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "eval(",
        "new Function",
        "document.write",
        "setTimeout(\"",
    ] {
        assert!(!js.contains(forbidden), "{forbidden}");
    }
    assert!(js.contains("X-OFA-Remote"));
    assert!(js.contains("textContent"));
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
