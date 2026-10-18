use super::*;

#[test]
fn rows_walk_the_chart_depth_first() {
    let company = parse(FULL).unwrap();
    let rows: Vec<(usize, &str)> = rows(&company)
        .into_iter()
        .map(|(depth, member)| (depth, member.id.as_str()))
        .collect();
    assert_eq!(rows, [(0, "ada"), (1, "bob"), (2, "cy")]);
}

#[test]
fn unchecked_cycles_end_the_walk() {
    let mut company = parse(FULL).unwrap();
    company.agents[0].reports_to = Some("cy".into());
    assert_eq!(org::cycle(&company), Some("ada"));
    assert!(rows(&company).len() <= company.agents.len());
}
