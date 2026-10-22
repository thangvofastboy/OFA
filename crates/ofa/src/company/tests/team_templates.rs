use super::*;

fn company_of(template: &Template) -> Company {
    parse(&template.text("Acme Co")).unwrap()
}

#[test]
fn every_template_id_is_a_valid_command_line_id() {
    for template in TEMPLATES {
        assert!(valid_id(template.id), "{}", template.id);
        assert!(!template.summary.is_empty());
    }
}

#[test]
fn the_lead_reviews_and_every_worker_hands_off_to_it() {
    for template in TEMPLATES {
        let company = company_of(template);
        let reviewers: Vec<&str> = company
            .roles
            .iter()
            .filter(|role| role.permissions.review)
            .map(|role| role.id.as_str())
            .collect();
        assert!(!reviewers.is_empty(), "{} has no reviewer", template.id);
        for handoff in &company.handoffs {
            let to = company
                .agents
                .iter()
                .find(|agent| agent.id == handoff.to)
                .unwrap();
            assert!(
                reviewers.contains(&to.role.as_str()),
                "{}: {} hands off to a member who cannot review",
                template.id,
                handoff.from
            );
        }
    }
}

#[test]
fn software_teams_are_gated_and_the_others_cannot_push() {
    for template in TEMPLATES.iter().filter(|t| t.id.starts_with("dev")) {
        let company = company_of(template);
        assert!(company.review_gate, "{}", template.id);
        assert!(company.roles.iter().any(|role| role.permissions.merge));
    }
    for id in ["support", "sales", "content", "finance", "hr"] {
        let company = company_of(&Template::parse(id).unwrap());
        assert!(
            company
                .roles
                .iter()
                .all(|role| !role.permissions.merge && role.permissions.push == PushScope::None),
            "{id}"
        );
    }
}

#[test]
fn caps_fit_inside_the_budget() {
    for template in TEMPLATES {
        let company = company_of(template);
        let hard = company.budgets.hard_usd.unwrap();
        for role in &company.roles {
            let cap = role.permissions.spend_cap_usd.unwrap();
            assert!(
                cap <= hard,
                "{}: {} caps above the hard budget",
                template.id,
                role.id
            );
        }
        assert!(company.budgets.per_run_hard_usd.unwrap() <= hard);
        assert!(company.budgets.soft_usd.unwrap() <= hard);
    }
}

#[test]
fn software_is_the_best_covered_kind_of_work() {
    let software = TEMPLATES.iter().filter(|t| t.id.starts_with("dev")).count();
    assert!(software >= 10, "{software} software templates");
}
