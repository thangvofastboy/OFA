use super::*;
use crate::company::Spend;
use gpui::TestAppContext;
use uuid::Uuid;

#[gpui::test]
fn a_run_spend_is_read_by_repository_and_run(cx: &mut TestAppContext) {
    let repo = Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git");
    cx.update(|cx| {
        assert_eq!(run_spend(repo, "r1", cx), None);
        cx.set_global(Spend::fixture([]).with_run(repo, "r1", 3.5));
        assert_eq!(run_spend(repo, "r1", cx), Some(3.5));
        assert_eq!(run_spend(repo, "r2", cx), None);
        assert_eq!(run_spend(Uuid::nil(), "r1", cx), None);
    });
}
