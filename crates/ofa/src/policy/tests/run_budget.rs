use super::*;

fn limited() -> Context {
    let mut company = company();
    company.budgets.per_run_hard_usd = Some(5.);
    context(company)
}

#[test]
fn a_run_past_its_limit_stops_agents_and_warns_the_user() {
    let mut context = limited();
    context.run_spend = Some(5.);
    assert_eq!(
        authorize(&context, &member("ada"), Intent::SendPrompt),
        Err(Denied::RunBudget { spend: 5., cap: 5. })
    );
    let grant = authorize(&context, &Actor::User, Intent::SendPrompt).unwrap();
    assert_eq!(
        grant.warning(),
        Some(&Warning::OverRunBudget { spend: 5., cap: 5. })
    );
    // Stopping or reviewing spends nothing, so the limit never blocks it.
    assert!(authorize(&context, &member("ada"), Intent::Stop).is_ok());
    assert!(authorize(&context, &member("rex"), Intent::Review(Verdict::Approve)).is_ok());
}

#[test]
fn a_run_under_its_limit_or_of_unknown_spend_goes_on() {
    let mut context = limited();
    context.run_spend = Some(4.99);
    assert!(authorize(&context, &member("ada"), Intent::RunE2e).is_ok());
    context.run_spend = None;
    assert!(authorize(&context, &member("ada"), Intent::RunE2e).is_ok());
}

#[test]
fn no_limit_means_no_check() {
    let mut context = context(company());
    context.run_spend = Some(1_000.);
    assert!(authorize(&context, &member("ada"), Intent::RunE2e).is_ok());
}
