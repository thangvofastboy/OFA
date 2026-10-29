use super::*;
use crate::{
    HerdrWindow,
    company::{Companies, Company, Member, RepoRule},
    sidebar::layout_tests::{REPO_KEY, fixture_window, snapshot},
};
use herdr_client::ConnectTarget;

fn ada() -> Member {
    Member {
        host: None,
        id: "ada".into(),
        kind: None,
        model: Some("opus".into()),
        name: "Ada".into(),
        persona: None,
        reports_to: None,
        role: "lead".into(),
        tuning: Default::default(),
    }
}

fn shop() -> Company {
    Company {
        name: "Shop".into(),
        slug: "shop".into(),
        agents: vec![ada()],
        repos: vec![RepoRule {
            path_or_remote: REPO_KEY.trim_end_matches("/.git").to_owned(),
            ..RepoRule::default()
        }],
        ..Company::default()
    }
}

fn connected(view: &mut HerdrWindow) {
    view.live.status = crate::state::ConnectionStatus::Connected;
    let snapshot_ref = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
    snapshot_ref.workspaces = snapshot(7).workspaces;
}

#[gpui::test]
fn work_for_a_member_opens_their_companys_repository(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            connected(view);
            assert!(matches!(
                view.open_member_dispatch(&shop(), &ada(), window, cx),
                Err(Error::Unsupported)
            ));
            view.endpoints[0].connection.target = ConnectTarget::Local;
            view.open_member_dispatch(&shop(), &ada(), window, cx)
                .unwrap();
        });
        // The repository's main checkout, w3, waits with Ada's choices.
        let staged = Staged::take(&ConnectTarget::Local, "w3", cx).unwrap();
        assert_eq!(staged.member.as_deref(), Some("ada"));
        assert_eq!(staged.routine, None);
        assert_eq!(staged.model.as_deref(), Some("opus"));
    });
}

#[gpui::test]
fn only_the_active_companys_members_are_given_work(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        Companies::fixture(vec![shop()], None).install(cx);
        assert!(matches!(
            assign("shop", "ada", cx),
            Err(Error::InactiveCompany { .. })
        ));
        Companies::fixture(vec![shop()], Some("shop")).install(cx);
        assert!(matches!(
            assign("shop", "bob", cx),
            Err(Error::UnknownMember { .. })
        ));
        assert!(matches!(assign("shop", "ada", cx), Err(Error::NoWindow)));
    });
}
