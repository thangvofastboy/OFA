//! Languages beyond syntect's own grammars, which `bat`'s set adds.
use super::*;

/// The tokens a whole file named `name` holding `text` colours.
fn file_tokens(name: &str, text: &str) -> Vec<Token> {
    colour_file(name, text, 100)
        .into_iter()
        .flatten()
        .map(|span| span.token)
        .collect()
}

#[test]
fn each_common_language_gets_coloured() {
    for (name, text) in [
        ("app.ts", "const total: number = 1;\n"),
        ("view.tsx", "export const App = () => <div>hi</div>;\n"),
        ("Cargo.toml", "[package]\nname = \"ofa\"\n"),
        ("Main.kt", "fun main() { val x = \"hi\" }\n"),
        ("App.swift", "let name = \"hi\"\n"),
        ("Dockerfile", "FROM rust:1\nRUN cargo build\n"),
        ("script.py", "def run():\n    return \"hi\"\n"),
        ("main.go", "package main\nfunc main() {}\n"),
        (
            "Controller.php",
            "<?php\nclass A { public function b() { return 'x'; } }\n",
        ),
        (
            "base.html.twig",
            "{% block body %}{{ 'hi'|trans }}{% endblock %}\n",
        ),
        ("index.html", "<div class=\"a\">hi</div>\n"),
        ("site.css", "a { color: red; content: \"x\"; }\n"),
        (
            "services.yaml",
            "services:\n    app.x:\n        class: 'App\\X'\n",
        ),
        ("composer.json", "{\"name\": \"app\"}\n"),
    ] {
        let tokens = file_tokens(name, text);
        assert!(
            tokens.contains(&Token::Keyword) || tokens.contains(&Token::String),
            "{name} is coloured: {tokens:?}"
        );
    }
}
