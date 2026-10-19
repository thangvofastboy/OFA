use super::*;

fn at_cap(on_behalf_of: Option<&str>) -> Context {
    let mut context = context(company());
    context.member_spend = Some(20.);
    context.on_behalf_of = on_behalf_of.map(str::to_owned);
    context
}

#[test]
fn the_user_dispatching_for_a_member_at_its_cap_is_warned_not_stopped() {
    let context = at_cap(Some("ada"));
    let grant = authorize(&context, &Actor::User, Intent::Dispatch).unwrap();
    assert_eq!(
        grant.warning(),
        Some(&Warning::SpendCap {
            member: "ada".into(),
            spend: 20.,
            cap: 20.
        })
    );
    assert_eq!(
        grant.warning().unwrap().to_string(),
        "Member ada spent $20.00, at or past its role's cap of $20.00"
    );
}

#[test]
fn an_agent_at_its_cap_is_stopped_even_without_on_behalf_of() {
    assert_eq!(
        authorize(&at_cap(None), &member("ada"), Intent::Dispatch),
        Err(Denied::SpendCap {
            member: "ada".into(),
            cap: 20.
        })
    );
}

#[test]
fn the_cap_needs_a_member_and_spending_work() {
    let context = at_cap(None);
    assert!(
        authorize(&context, &Actor::User, Intent::Dispatch)
            .unwrap()
            .warning()
            .is_none()
    );
    assert!(
        authorize(&at_cap(Some("ada")), &Actor::User, Intent::Stop)
            .unwrap()
            .warning()
            .is_none()
    );
    let mut under = at_cap(Some("ada"));
    under.member_spend = Some(15.99);
    assert!(
        authorize(&under, &Actor::User, Intent::Dispatch)
            .unwrap()
            .warning()
            .is_none()
    );
    assert!(matches!(
        authorize(&at_cap(Some("zed")), &Actor::User, Intent::Dispatch),
        Err(Denied::UnknownMember { .. })
    ));
}

#[test]
fn nearing_the_cap_warns_user_and_agent_alike_without_stopping() {
    let mut near = at_cap(Some("ada"));
    near.member_spend = Some(16.);
    let warned = Warning::SpendCapNear {
        member: "ada".into(),
        spend: 16.,
        cap: 20.,
    };
    let grant = authorize(&near, &Actor::User, Intent::Dispatch).unwrap();
    assert_eq!(grant.warning(), Some(&warned));
    assert_eq!(
        grant.warning().unwrap().to_string(),
        "Member ada spent $16.00 of its role's cap of $20.00"
    );
    let grant = authorize(&near, &member("ada"), Intent::Dispatch).unwrap();
    assert_eq!(grant.warning(), Some(&warned));
    near.member_spend = Some(15.99);
    assert!(
        authorize(&near, &Actor::User, Intent::Dispatch)
            .unwrap()
            .warning()
            .is_none()
    );
}
