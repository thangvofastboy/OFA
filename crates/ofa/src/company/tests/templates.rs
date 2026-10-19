use super::*;

#[test]
fn every_template_is_a_valid_company_with_a_handoff() {
    let mut seen = std::collections::HashSet::new();
    for template in TEMPLATES {
        assert!(seen.insert(template.id), "{} repeats", template.id);
        let text = template.text("Acme Co");
        check_text("acme-co", &text).unwrap_or_else(|error| panic!("{}: {error}", template.id));
        let company = parse(&text).unwrap();
        assert_eq!(company.name, "Acme Co");
        assert!(!company.agents.is_empty() && !company.handoffs.is_empty());
        assert_eq!(Template::parse(template.id).unwrap(), *template);
    }
    assert!(matches!(
        Template::parse("nope"),
        Err(Error::NoTemplate { .. })
    ));
}

#[test]
fn a_name_with_quotes_stays_one_toml_string() {
    let text = Template::parse("dev").unwrap().text("A \"B\"\nC");
    check_text("a-b-c", &text).unwrap();
    assert_eq!(parse(&text).unwrap().name, "A \"B\"\nC");
}

#[test]
fn creating_from_a_template_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let template = Template::parse("seo").unwrap();
    let (slug, path) = create_from(dir.path(), "Shop", &template.text("Shop")).unwrap();
    assert_eq!(slug, "shop");
    let (again, other) = create_from(dir.path(), "Shop", &template.text("Shop")).unwrap();
    assert_eq!(again, "shop-2");
    assert_ne!(path, other);
    assert_eq!(load_file(&path).unwrap().agents.len(), 3);
}
