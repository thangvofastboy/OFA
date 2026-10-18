use super::*;
use crate::gates::GateKind;

#[test]
fn a_gate_request_has_a_stable_wire_form() {
    let request = Request::Work(Call {
        caller: Caller::default(),
        op: WorkOp::Gate {
            run: "r1".into(),
            gate: GateKind::Review,
        },
    });
    let text = serde_json::to_string(&request).unwrap();
    assert!(
        text.ends_with(r#""op":{"op":"gate","run":"r1","gate":"review"}}"#),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), request);
    let unknown = text.replace(r#""gate":"review""#, r#""gate":"lint""#);
    assert!(serde_json::from_str::<Request>(&unknown).is_err());
}
