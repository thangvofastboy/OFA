use crate::assist::context_compressor::{CompressionPolicy, ContextCompressor};

#[test]
fn strips_progress_bars_and_estimates_savings() {
    let raw = r#"
Downloading [===================>       ] 75% 1.2MB/s
Downloading [========================>] 100% 2.4MB/s
error[E0425]: cannot find value `foo` in this scope
  --> src/main.rs:12:5
   |
12 |     foo.bar();
   |     ^^^ not found in this scope
"#;

    let res = ContextCompressor::compress(raw, CompressionPolicy::StrictCoreOnly);

    assert!(res.text.contains("error[E0425]"));
    assert!(res.text.contains("--> src/main.rs:12:5"));
    assert!(!res.text.contains("1.2MB/s"));
    assert!(res.savings_percentage > 20.0);
    assert!(res.compressed_tokens_est < res.original_tokens_est);
}

#[test]
fn balanced_preserves_warnings_and_test_failures() {
    let raw = r#"
running 2 tests
test test_foo ... ok
test test_bar ... FAILED
failures:
---- test_bar stdout ----
thread 'test_bar' panicked at 'assertion failed: 42 == 0', tests/bar.rs:10:9
warning: unused variable `x`
"#;

    let res = ContextCompressor::compress(raw, CompressionPolicy::Balanced);

    assert!(res.text.contains("panicked at"));
    assert!(res.text.contains("assertion failed"));
    assert!(res.text.contains("warning: unused variable"));
}
