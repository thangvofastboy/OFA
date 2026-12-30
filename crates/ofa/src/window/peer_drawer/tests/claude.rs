use super::*;
use crate::window::peer_drawer::claude::confirm_for_preview;

#[test]
fn claude_preview_confirm_names_the_peer_and_sanitizes_tab_and_text() {
    let preview = source::PeerClaudePreview {
        danger: "destructive".into(),
        host: "dev\nbox".into(),
        host_id: "local".into(),
        idle_only: true,
        tab: "Main\tTab".into(),
        text: "/mods\x07 reset".into(),
        token: "0123456789abcdef0123456789abcdef".into(),
    };
    let confirm = confirm_for_preview("peer-a", &preview, "Reset\nmods");
    // The secret is kept under the paired peer's host, not the far
    // computer's own endpoint label, which shows only in the detail.
    assert_eq!(confirm.host, "peer-a");
    assert!(confirm.detail.starts_with("peer-a: "));
    assert!(confirm.detail.contains("dev box"));
    assert!(confirm.danger());
    assert!(!confirm.title.chars().any(char::is_control));
    assert!(!confirm.detail.chars().any(char::is_control));
    assert!(confirm.detail.contains("Main Tab"));
    assert!(confirm.detail.contains("/mods  reset"));
    assert_eq!(
        confirm.action,
        ConfirmKind::ClaudeSend {
            confirmed: true,
            token: preview.token,
        }
    );
}

#[gpui::test]
fn claude_panel_renders_pane_picker_and_grouped_commands(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.simulate_resize(size(px(1000.), px(700.)));
    view.update(cx, |this, cx| {
        let mut drawer = PeerDrawer::new(vec![peer("a", "Alpha")], None);
        drawer.section = PeerSection::Claude;
        let (serial, _) = drawer.begin_fetch();
        drawer.apply_claude(
            serial,
            Ok((
                vec![PeerAgentPane {
                    host_id: Some("local".into()),
                    label: "Claude Main".into(),
                    pane_id: "p1".into(),
                }],
                vec![
                    PeerClaudeCommand {
                        danger: "destructive".into(),
                        group_id: "mods".into(),
                        group_label: "/mods".into(),
                        has_slots: false,
                        id: "mods-reset".into(),
                        idle_only: true,
                        label: "Reset".into(),
                        section: "General".into(),
                        template: "/mods reset".into(),
                    },
                    PeerClaudeCommand {
                        danger: "none".into(),
                        group_id: "mods".into(),
                        group_label: "/mods".into(),
                        has_slots: true,
                        id: "mods-note".into(),
                        idle_only: false,
                        label: "Note".into(),
                        section: "General".into(),
                        template: "/mods note <text>".into(),
                    },
                ],
            )),
        );
        assert_eq!(drawer.selected_claude_pane.as_deref(), Some("p1"));
        this.peer_drawer = Some(drawer);
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| full_draw(window, cx).clear(cx));

    for selector in [
        "peer-claude-panel",
        "peer-claude-panes",
        "peer-claude-cmd-mods-reset",
        "peer-claude-cmd-mods-note",
    ] {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "missing selector {selector}"
        );
    }
}
