use super::*;
use pricing::Pricing;

fn input_price(pricing: &Pricing, model: &str) -> Option<f64> {
    pricing.price(model).map(|price| price.input)
}

#[test]
fn a_model_takes_the_price_of_its_longest_matching_key() {
    let pricing = Pricing::bundled().unwrap();
    for (model, input) in [
        ("claude-sonnet-4-5-20250929", 3.0),
        ("claude-opus-4-1-20250805", 15.0),
        ("claude-opus-4-5-20251101", 5.0),
        ("claude-opus-5-5", 4.0),
        ("claude-opus-5", 5.0),
        ("claude-haiku-4-5-20251001", 1.0),
        ("Claude-Fable-5-1", 10.0),
        ("anthropic/claude-sonnet-5-5", 2.0),
        ("us.anthropic.claude-haiku-5-5", 0.1),
        ("gpt-5-codex", 1.25),
        ("gpt-5.1-codex-mini", 0.25),
        ("gpt-5-mini-2025-08-07", 0.25),
        ("o4-mini", 1.1),
    ] {
        assert_eq!(input_price(&pricing, model), Some(input), "{model}");
    }
    assert_eq!(pricing.price("llama-3"), None);
    assert_eq!(pricing.price("unknown"), None);
}

#[test]
fn missing_cache_prices_follow_the_input_price() {
    let pricing = Pricing::bundled().unwrap();
    let price = pricing.price("gpt-5").unwrap();
    assert_eq!(price.cache_read, 0.125);
    assert_eq!(price.cache_write, 1.5625);
}

#[test]
fn a_cost_is_tokens_times_price_per_million_in_micro_dollars() {
    let pricing = Pricing::bundled().unwrap();
    // Sonnet 4.5: $3 in, $15 out, $3.75 cache write, $0.30 cache read.
    let cost = pricing.micro_usd(
        "claude-sonnet-4-5",
        &tokens(1_000_000, 100_000, 10_000, 2_000),
    );
    assert_eq!(cost, Some(3_000_000 + 1_500_000 + 3_000 + 7_500));
    assert_eq!(pricing.micro_usd("mystery", &tokens(1, 1, 1, 1)), None);
}

#[test]
fn an_override_replaces_and_adds_models_and_a_missing_one_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pricing.toml");
    assert_eq!(
        Pricing::load(Some(&path)).unwrap(),
        Pricing::bundled().unwrap()
    );
    std::fs::write(
        &path,
        "[models.\"claude-sonnet-4\"]\ninput = 1.0\noutput = 2.0\n\n[models.\"my-model\"]\ninput = 0.5\noutput = 0.5\ncache_read = 0.0\n",
    )
    .unwrap();
    let pricing = Pricing::load(Some(&path)).unwrap();
    assert_eq!(input_price(&pricing, "claude-sonnet-4-5"), Some(1.0));
    assert_eq!(input_price(&pricing, "my-model-v2"), Some(0.5));
    assert_eq!(pricing.price("my-model").unwrap().cache_read, 0.0);
    assert_eq!(input_price(&pricing, "claude-opus-5-5"), Some(4.0));
}

#[test]
fn a_broken_override_is_refused_with_its_cause() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pricing.toml");
    std::fs::write(&path, "[models.\"x\"]\ninput = \"cheap\"\n").unwrap();
    let error = Pricing::load(Some(&path)).unwrap_err();
    assert!(matches!(error, Error::Pricing { .. }));
    assert!(std::error::Error::source(&error).is_some());

    std::fs::write(&path, "[models.\"x\"]\ninput = -1.0\noutput = 1.0\n").unwrap();
    assert!(matches!(
        Pricing::load(Some(&path)).unwrap_err(),
        Error::Price { model, .. } if model == "x"
    ));
    std::fs::write(&path, "[models.\"x\"]\ninput = nan\noutput = 1.0\n").unwrap();
    assert!(matches!(
        Pricing::load(Some(&path)).unwrap_err(),
        Error::Price { .. }
    ));

    std::fs::write(&path, "[prices]\n").unwrap();
    assert!(matches!(
        Pricing::load(Some(&path)).unwrap_err(),
        Error::Pricing { .. }
    ));

    let big = " ".repeat(pricing::MAX_OVERRIDE_BYTES as usize + 1);
    std::fs::write(&path, big).unwrap();
    assert!(matches!(
        Pricing::load(Some(&path)).unwrap_err(),
        Error::PricingTooLarge { .. }
    ));
}
