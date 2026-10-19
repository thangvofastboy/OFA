use crate::routines::scheduler::{Due, Scheduler};

fn due(routine: &str, report: Option<&str>) -> Due {
    Due {
        company: "shop".into(),
        routine: routine.into(),
        at: chrono::Utc::now(),
        catch_up: false,
        report: report.map(str::to_owned),
    }
}

#[gpui::test]
fn a_digest_offer_keeps_the_newest_report_for_the_phone(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        cx.set_global(Scheduler::default());
        cx.global_mut::<Scheduler>().offer(due("nightly", None));
        assert_eq!(Scheduler::latest_digest(cx), None);
        let scheduler = cx.global_mut::<Scheduler>();
        scheduler.offer(due("daily", Some("first")));
        scheduler.offer(due("nightly", None));
        scheduler.offer(due("daily", Some("second")));
        assert_eq!(Scheduler::latest_digest(cx), Some("second"));
        assert_eq!(Scheduler::pending(cx).len(), 2, "one notice per routine");
    });
}
