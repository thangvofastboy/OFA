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

#[test]
fn a_failing_test_line_and_its_location_survive_strict_mode() {
    let raw = "running 1 test\ntest parse::bad ... FAILED\nthread 'parse::bad' panicked at src/parse.rs:9:5:\nexpected Some, got None\n";
    let res = ContextCompressor::compress(raw, CompressionPolicy::StrictCoreOnly);
    assert!(res.text.contains("test parse::bad ... FAILED"));
    assert!(res.text.contains("panicked at src/parse.rs:9:5"));
}

#[test]
fn an_empty_or_pure_noise_input_compresses_to_nothing_and_saves_nothing() {
    let res = ContextCompressor::compress("", CompressionPolicy::Balanced);
    assert!(res.text.is_empty());
    assert_eq!(res.savings_percentage, 0.0);
    let noise = "Downloading [=====>] 10% 1MB/s\nDownloading [==========>] 100% 2MB/s\n";
    let res = ContextCompressor::compress(noise, CompressionPolicy::Balanced);
    assert!(!res.text.contains("MB/s"));
}
