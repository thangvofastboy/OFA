use super::*;

#[gpui::test]
fn a_lane_takes_a_persona_once_the_switch_is_on(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(crate::sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.live.status = crate::state::ConnectionStatus::Connected;
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
            let snapshot = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            snapshot.workspaces = crate::sidebar::layout_tests::snapshot(7).workspaces;
            view.open_workspace_menu("w4", Default::default(), window, cx);
            view.activate_workspace_menu(WorkspaceMenuAction::FanOut, window, cx);
            view.fan_out
                .as_mut()
                .unwrap()
                .agents_for_test(vec![crate::teleport::AgentKind::Claude]);
        })
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("fan-out-persona-0").is_none(),
        "no lane yet, and the switch is off"
    );
    let more = cx.debug_bounds("fan-out-more-0").unwrap();
    cx.simulate_click(more.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("fan-out-persona-0").is_none(),
        "lanes get no persona chip until personas are offered"
    );
    let switch = cx.debug_bounds("fan-out-personas").unwrap();
    cx.simulate_click(switch.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    let chip = cx.debug_bounds("fan-out-persona-0").unwrap();
    cx.simulate_click(chip.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    // Choice 0 is "No persona"; choice 1 is the first bundled persona.
    let choice = cx.debug_bounds("fan-out-persona-choice-1").unwrap();
    cx.simulate_click(choice.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, cx| {
        let fan_out = view.read(cx).fan_out.as_ref().unwrap();
        assert_eq!(
            fan_out.persona_for_test(0),
            Some(crate::personas::all()[0].id)
        );
    });
    assert!(
        cx.debug_bounds("fan-out-persona-choice-1").is_none(),
        "choosing closes the list"
    );
}
