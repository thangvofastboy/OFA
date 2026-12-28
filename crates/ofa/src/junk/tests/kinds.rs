use crate::junk::kinds::{Kind, NEVER, Names, Reach, kind, never, ofa_tool};

fn argv(line: &str) -> Vec<String> {
    line.split(' ').map(str::to_owned).collect()
}

/// Names that hit no never-list row.
fn plain(argv0: &str) -> Names<'_> {
    Names {
        argv0,
        exe: None,
        name: "plain",
    }
}

fn kind_of(line: &str) -> Option<Kind> {
    let words = argv(line);
    kind(&plain(&words[0]), &words)
}

#[test]
fn every_kind_row_matches() {
    let rows = [
        (
            "/home/u/app/node_modules/.bin/vite --port 5173",
            Kind::DevServer,
        ),
        (
            "node /home/u/app/node_modules/.bin/next dev",
            Kind::DevServer,
        ),
        (
            "node /home/u/app/node_modules/nuxi/bin/nuxi.mjs dev",
            Kind::DevServer,
        ),
        ("astro dev", Kind::DevServer),
        ("webpack serve", Kind::DevServer),
        ("webpack-dev-server", Kind::DevServer),
        ("parcel index.html", Kind::DevServer),
        (
            "node /u/node_modules/.bin/react-scripts start",
            Kind::DevServer,
        ),
        ("nodemon server.js", Kind::DevServer),
        ("ts-node-dev src/index.ts", Kind::DevServer),
        ("tsx watch src/index.ts", Kind::DevServer),
        ("esbuild app.ts --bundle --serve=8000", Kind::DevServer),
        ("esbuild app.ts --watch", Kind::DevServer),
        ("npm run dev", Kind::DevServer),
        ("npm start", Kind::DevServer),
        ("pnpm dev", Kind::DevServer),
        ("pnpm run serve", Kind::DevServer),
        ("yarn watch", Kind::DevServer),
        ("bun run dev", Kind::DevServer),
        (
            "node /usr/lib/node_modules/npm/bin/npm-cli.js run dev",
            Kind::DevServer,
        ),
        ("python3 -m http.server 8000", Kind::DevServer),
        ("/usr/bin/python3.12 -m http.server", Kind::DevServer),
        ("uvicorn main:app --reload", Kind::DevServer),
        ("python -m uvicorn main:app", Kind::DevServer),
        ("gunicorn app:app", Kind::DevServer),
        ("flask run", Kind::DevServer),
        ("python manage.py runserver", Kind::DevServer),
        ("ruby bin/rails server", Kind::DevServer),
        ("rails s", Kind::DevServer),
        ("puma 6.4.0 (tcp://0.0.0.0:3000) [app]", Kind::DevServer),
        ("php artisan serve", Kind::DevServer),
        ("php -S localhost:8000", Kind::DevServer),
        ("cargo watch -x run", Kind::DevServer),
        ("trunk serve", Kind::DevServer),
        ("hugo server -D", Kind::DevServer),
        ("jekyll serve", Kind::DevServer),
        ("air", Kind::DevServer),
        (
            "node /u/app/node_modules/.bin/jest --watch",
            Kind::TestRunner,
        ),
        ("vitest", Kind::TestRunner),
        ("mocha test", Kind::TestRunner),
        ("playwright test", Kind::TestRunner),
        ("cypress run", Kind::TestRunner),
        ("pytest -x", Kind::TestRunner),
        ("python3 -m pytest", Kind::TestRunner),
        ("cargo test -p ofa", Kind::TestRunner),
        ("cargo +nightly test", Kind::TestRunner),
        ("cargo nextest run", Kind::TestRunner),
        ("go test ./...", Kind::TestRunner),
        (
            "/home/u/ofa/target/debug/deps/ofa-0123abcd --nocapture",
            Kind::TestRunner,
        ),
        (
            "/home/u/ofa/target/x86_64-unknown-linux-gnu/debug/deps/ofa-0123abcd",
            Kind::TestRunner,
        ),
        ("mcp-server-fetch", Kind::McpServer),
        ("/home/u/.local/bin/github-mcp", Kind::McpServer),
        ("mcp-remote https://example.com", Kind::McpServer),
        (
            "node /home/u/.npm/_npx/1a2b/node_modules/@modelcontextprotocol/server-filesystem/dist/index.js /tmp",
            Kind::McpServer,
        ),
        (
            "node /home/u/.npm/_npx/1a2b/node_modules/chrome-devtools-mcp/build/src/index.js",
            Kind::McpServer,
        ),
        (
            "npx -y @modelcontextprotocol/server-memory",
            Kind::McpServer,
        ),
        ("npm exec chrome-devtools-mcp@1.11.0", Kind::McpServer),
        ("uvx mcp-server-time", Kind::McpServer),
        ("bunx context7-mcp@latest", Kind::McpServer),
        ("claude --resume 99dd", Kind::ChildClaude),
        (
            "node /usr/lib/node_modules/@anthropic-ai/claude-code/cli.js",
            Kind::ChildClaude,
        ),
    ];
    for (line, expected) in rows {
        assert_eq!(kind_of(line), Some(expected), "{line}");
    }
}

#[test]
fn a_retitled_process_is_read_as_its_title() {
    // Node's `process.title` rewrites the whole command line as one word.
    let words = vec!["npm run dev".to_owned()];
    assert_eq!(kind(&plain(&words[0]), &words), Some(Kind::DevServer));
}

#[test]
fn bare_interpreters_and_package_managers_are_no_kind() {
    for line in [
        "node",
        "node server.js",
        "node /home/u/app/main.js monitor",
        "python",
        "python3 app.py",
        "python3 -m venv .venv",
        "npm",
        "npm install",
        "npm run build",
        "pnpm install",
        "yarn",
        "bun app.ts",
        "cargo build --bin test",
        "cargo check",
        "go build",
        "php index.php",
        "ruby script.rb",
        "next-gen-tool",
        "nextest",
        "/home/u/ofa/target/debug/ofa",
        "/home/u/deps/tool",
        "node /home/u/work/my-mcp/dev.js",
        "/home/u/.claude/plugins/cache/x/bin/mcp.mjs",
        "",
    ] {
        assert_eq!(kind_of(line), None, "{line:?}");
    }
}

#[test]
fn every_never_list_name_wins_over_a_matching_argv() {
    let words = argv("vite --port 5173");
    for (pattern, _) in NEVER {
        let name = pattern.trim_end_matches('*');
        let by_name = Names {
            argv0: "vite",
            exe: None,
            name,
        };
        let by_exe = Names {
            argv0: "vite",
            exe: Some(name),
            name: "vite",
        };
        let by_argv0 = Names {
            argv0: name,
            exe: None,
            name: "vite",
        };
        for names in [by_name, by_exe, by_argv0] {
            assert!(never(&names).is_some(), "{names:?}");
            assert_eq!(kind(&names, &words), None, "{names:?}");
            assert!(!ofa_tool(&names, &argv("rust-analyzer")), "{names:?}");
        }
    }
}

#[test]
fn the_never_list_has_two_reaches() {
    let reach = |name| {
        never(&Names {
            argv0: name,
            exe: None,
            name,
        })
    };
    for name in [
        "tmux",
        "screen",
        "zellij",
        "sshd",
        "code",
        "nvim",
        "vim",
        "emacs",
        "zed",
        "ofa",
        "herdr",
        "herdr-server",
    ] {
        assert_eq!(reach(name), Some(Reach::Descendants), "{name}");
    }
    for name in [
        "sh",
        "bash",
        "zsh",
        "fish",
        "ssh",
        "ssh-agent",
        "gpg-agent",
        "systemd",
        "dbus-daemon",
        "firefox",
        "chromium",
        "docker",
        "dockerd",
        "containerd-shim",
        "podman",
        "sudo",
        "su",
        "pkexec",
    ] {
        assert_eq!(reach(name), Some(Reach::Itself), "{name}");
    }
    assert_eq!(reach("vite"), None);
    assert_eq!(reach("sshfs"), None);
    assert_eq!(reach("ofa-helper"), None);
}

#[test]
fn a_login_shell_and_a_path_are_read_by_basename() {
    for argv0 in ["-zsh", "/usr/bin/bash", "/opt/ofa/bin/ofa"] {
        assert!(never(&plain(argv0)).is_some(), "{argv0}");
    }
}

#[test]
fn names_with_control_characters_match_nothing() {
    // A prefix row (`mcp-*`) would otherwise take a name that only starts
    // like one.
    for line in [
        "vite\u{1b}[31m",
        "cl\u{0}aude",
        "npm run dev\u{7}",
        "mcp-\u{1b}[2Jx",
    ] {
        assert_eq!(kind_of(line), None, "{line:?}");
    }
    let names = Names {
        argv0: "rust-analyzer\n",
        exe: None,
        name: "x",
    };
    assert!(!ofa_tool(&names, &argv("rust-analyzer\n")));
}

fn tool(line: &str) -> bool {
    let words = argv(line);
    ofa_tool(&plain(&words[0]), &words)
}

#[test]
fn the_tool_table_covers_every_server_and_adapter() {
    let started: Vec<_> = crate::lsp::server_commands()
        .chain(crate::dap::adapter_commands())
        .collect();
    assert!(!started.is_empty());
    for (command, args) in started {
        let line = std::iter::once(command)
            .chain(args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(tool(&line), "{line}");
        assert!(tool(&format!("/opt/tools/bin/{line}")), "{line}");
        // A script runs as its interpreter, the script's path after it.
        if !matches!(command, "python3") {
            assert!(tool(&format!("node /usr/local/bin/{line}")), "{line}");
        }
    }
}

#[test]
fn the_helpers_of_tools_are_tools() {
    for line in [
        "/home/u/.rustup/toolchains/stable/libexec/rust-analyzer-proc-macro-srv",
        "node /home/u/app/node_modules/typescript/lib/tsserver.js --serverMode partialSemantic",
        "node /home/u/app/node_modules/typescript/lib/typingsInstaller.js",
        "/usr/bin/python3.12 -m debugpy.adapter",
    ] {
        assert!(tool(line), "{line}");
    }
}

#[test]
fn what_a_debug_adapter_runs_is_no_tool() {
    for line in [
        "python3",
        "python3 app.py",
        "python3 -m debugpy.launcher --connect 5678",
        "node",
        "node server.js",
        "/tmp/__debug_bin3141592",
        "/home/u/app/target/debug/app",
        "vite",
        "",
    ] {
        assert!(!tool(line), "{line:?}");
    }
}

#[test]
fn real_session_holder_names_protect_their_descendants() {
    // As `ps -o comm` shows them, not built from the table.
    for name in [
        "tmux: server",
        "tmux",
        "sshd-session",
        "sshd",
        "SCREEN",
        "screen",
        "zellij",
        "zed-editor",
        "code",
        "code-insiders",
        "codium",
        "emacs",
        "emacs-29.3",
        "nvim",
        "vim",
    ] {
        let names = Names {
            argv0: "x",
            exe: None,
            name,
        };
        assert_eq!(never(&names), Some(Reach::Descendants), "{name}");
    }
}

#[test]
fn protecting_descendants_wins_over_a_self_only_name() {
    let names = Names {
        argv0: "-zsh",
        exe: Some("tmux"),
        name: "zsh",
    };
    assert_eq!(never(&names), Some(Reach::Descendants));
    let names = Names {
        argv0: "sshd",
        exe: Some("bash"),
        name: "bash",
    };
    assert_eq!(never(&names), Some(Reach::Descendants));
}

#[test]
fn a_title_with_a_control_character_is_not_split_into_a_match() {
    let words = vec!["npm run\tdev".to_owned()];
    assert_eq!(kind(&plain(&words[0]), &words), None);
}

#[test]
fn an_argument_cut_at_the_bound_matches_no_rule_at_its_end() {
    let long = format!("/home/u/{}-mcp", "a".repeat(600));
    let argv = crate::junk::facts::bounded_argv(&[std::ffi::OsString::from(long.as_str())]);
    assert_eq!(kind(&plain(&argv[0]), &argv), None);
    let whole = format!("/home/u/{}-mcp", "a".repeat(100));
    assert_eq!(kind_of(&whole), Some(Kind::McpServer));
}

#[test]
fn gui_editors_and_supervisors_protect_their_descendants() {
    for name in [
        "cursor",
        "windsurf",
        "idea",
        "pycharm",
        "webstorm",
        "goland",
        "clion",
        "rustrover",
        "rider",
        "phpstorm",
        "pm2",
        "PM2 v5.3.0: God",
        "supervisord",
        "forever",
        "overmind",
        "foreman",
    ] {
        let names = Names {
            argv0: "x",
            exe: None,
            name,
        };
        assert_eq!(never(&names), Some(Reach::Descendants), "{name}");
    }
}

#[test]
fn a_rewritten_title_is_read_by_its_first_word() {
    for argv0 in [
        "PM2 v5.3.0: God Daemon (/home/u/.pm2)",
        "sshd: u@pts/0",
        "tmux: server",
    ] {
        let names = Names {
            argv0,
            exe: None,
            name: "x",
        };
        assert_eq!(never(&names), Some(Reach::Descendants), "{argv0}");
    }
    // A path's first word is the whole path, which no row matches.
    assert_eq!(never(&plain("/home/u/bin/vite")), None);
}

#[test]
fn a_cut_program_word_reads_as_no_program() {
    // A prefix row (`mcp-*`) would match the cut word's start.
    for line in [
        "mcp-server-a…",
        "node /home/u/node_modules/.bin/mcp-…",
        "npx mcp-remo…",
    ] {
        assert_eq!(kind_of(line), None, "{line}");
    }
    assert!(!tool("rust-analyzer-proc-macro-s…"));
}
