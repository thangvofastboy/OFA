//! The cancel confirm: it counts only the open tasks a cancel takes with
//! it, and a command never reports it asked while another dialog hides it.
use super::tasks::{show, task, view};
use crate::ledger::TaskState;
use crate::orchestrator::{TaskStartPrefill, view::tasks::tree};
use gpui::TestAppContext;
use std::{cell::RefCell, rc::Rc};

#[test]
fn the_confirm_counts_open_sub_tasks_not_siblings() {
    let tasks = vec![
        task(1, None, TaskState::Running),
        task(2, Some(1), TaskState::Running),
        task(3, Some(2), TaskState::Queued),
        task(4, Some(1), TaskState::Running),
        task(5, Some(2), TaskState::Done),
        task(6, Some(3), TaskState::AwaitingApproval),
    ];
    assert_eq!(tree::open_descendants(&tasks, 2), 2, "3 and 6, not 4");
    assert_eq!(tree::open_descendants(&tasks, 4), 0);
    assert_eq!(tree::open_descendants(&tasks, 1), 4);
    assert_eq!(tree::open_descendants(&tasks, 99), 0);
}

#[gpui::test]
fn a_command_cannot_ask_to_cancel_under_the_start_dialog(cx: &mut TestAppContext) {
    let (view, cx) = view(cx);
    show(&view, cx, vec![task(1, None, TaskState::Running)]);
    let answers: Rc<RefCell<Vec<crate::tasks::Result<()>>>> = Rc::default();
    view.update(cx, |view, cx| {
        view.open_task_start(TaskStartPrefill::default(), cx);
        assert!(view.tasks.start.is_some());
        let answers = answers.clone();
        view.ask_cancel_task_by_id(1, move |asked| answers.borrow_mut().push(asked), cx);
        assert_eq!(view.tasks.confirm_cancel, None);
    });
    assert!(matches!(
        answers.borrow()[..],
        [Err(crate::tasks::Error::DialogOpen)]
    ));
}
