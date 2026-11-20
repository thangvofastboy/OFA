use super::*;
use crate::browser::Store;

fn caller(daemon: Option<&str>, pane: Option<&str>) -> Caller {
    Caller {
        pane_id: pane.map(str::to_owned),
        daemon_socket: daemon.map(str::to_owned),
        ..Caller::default()
    }
}

fn page() -> Option<Location> {
    Some(Location::Web {
        url: WebUrl::try_from("https://a.test/").unwrap(),
    })
}

#[gpui::test]
fn reload_only_reaches_tabs_opened_on_the_callers_own_daemon(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let mut store = Store::default();
        // The same pane ID on two daemons: two sessions' panes can share one.
        for daemon in ["/mine/herdr-client.sock", "/other/herdr-client.sock"] {
            store
                .open(
                    Scope::local(Path::new(daemon)),
                    "w_1",
                    page(),
                    Some("w_1:p1".into()),
                )
                .unwrap();
        }
        store
            .open(
                Scope::local(Path::new("/mine/herdr-client.sock")),
                "w_1",
                page(),
                Some("w_1:p2".into()),
            )
            .unwrap();
        cx.set_global(store);
        let reload = |daemon, pane, cx: &mut App| reload(&caller(daemon, pane), cx);
        assert_eq!(
            reload(Some("/mine/herdr-client.sock"), Some("w_1:p1"), cx),
            Response::Reloaded { tabs: 1 }
        );
        assert_eq!(
            reload(Some("/other/herdr-client.sock"), Some("w_1:p1"), cx),
            Response::Reloaded { tabs: 1 }
        );
        assert_eq!(
            reload(Some("/third/herdr-client.sock"), Some("w_1:p1"), cx),
            Response::Reloaded { tabs: 0 }
        );
    });
}

#[gpui::test]
fn reload_refuses_a_caller_without_a_pane_or_a_daemon(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        cx.set_global(Store::default());
        for caller in [
            caller(Some("/mine/herdr-client.sock"), None),
            caller(None, Some("w_1:p1")),
        ] {
            assert!(matches!(
                reload(&caller, cx),
                Response::Error {
                    code: ErrorCode::InvalidRequest,
                    ..
                }
            ));
        }
    });
}
