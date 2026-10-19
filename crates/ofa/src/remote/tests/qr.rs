use crate::remote::qr::{Code, QrError, capacity, encode};

/// The code as rows of `#` and `.`.
fn rows(code: &Code) -> Vec<String> {
    (0..code.size())
        .map(|y| {
            (0..code.size())
                .map(|x| if code.dark(x, y) { '#' } else { '.' })
                .collect()
        })
        .collect()
}

#[test]
fn dump_for_decoding() {
    // Run by hand: QR_DUMP=/path cargo test dump_for_decoding. A no-op otherwise.
    let Some(dir) = std::env::var_os("QR_DUMP") else {
        return;
    };
    let texts = [
        "http://100.101.102.103:7878/#code=123456",
        "A",
        "http://192.168.1.5:7878/#code=000000",
        &"x".repeat(100),
        &"http://example.test/".repeat(8),
        &"y".repeat(capacity()),
    ];
    for (index, text) in texts.iter().enumerate() {
        let code = encode(text).unwrap();
        let path = std::path::Path::new(&dir).join(format!("{index}.txt"));
        std::fs::write(path, format!("{text}\n{}\n", rows(&code).join("\n"))).unwrap();
    }
}

#[test]
fn the_size_follows_the_smallest_version_that_fits() {
    assert_eq!(encode("A").unwrap().size(), 21);
    assert_eq!(encode(&"a".repeat(14)).unwrap().size(), 21);
    assert_eq!(encode(&"a".repeat(15)).unwrap().size(), 25);
    assert_eq!(encode(&"a".repeat(capacity())).unwrap().size(), 57);
    assert_eq!(
        encode(&"a".repeat(capacity() + 1)),
        Err(QrError::TooLong {
            bytes: capacity() + 1,
            limit: capacity()
        })
    );
    assert_eq!(capacity(), 213);
}

#[test]
fn the_fixed_patterns_are_where_the_standard_puts_them() {
    let code = encode("http://192.168.1.5:7878/#code=123456").unwrap();
    let n = code.size();
    for (ox, oy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
        for d in 0..7 {
            for (x, y) in [
                (ox + d, oy),
                (ox + d, oy + 6),
                (ox, oy + d),
                (ox + 6, oy + d),
            ] {
                assert!(code.dark(x, y), "finder ring at {x},{y}");
            }
        }
        for x in 2..5 {
            for y in 2..5 {
                assert!(code.dark(ox + x, oy + y), "finder core");
            }
        }
        for d in 1..6 {
            assert!(
                !code.dark(ox + d, oy + 1) && !code.dark(ox + 1, oy + d),
                "finder gap"
            );
        }
    }
    for i in 8..n - 8 {
        assert_eq!(code.dark(i, 6), i % 2 == 0, "timing row at {i}");
        assert_eq!(code.dark(6, i), i % 2 == 0, "timing column at {i}");
    }
    assert!(code.dark(8, n - 8), "the always-dark module");
}

/// A code's two copies of the format word agree, and are one of the 32
/// valid BCH words (so a decoder reads the same level and mask twice).
#[test]
fn the_format_word_is_written_twice_and_is_valid() {
    let code = encode("http://100.64.0.1:7878/#code=000123").unwrap();
    let n = code.size();
    let bit = |x: usize, y: usize| usize::from(code.dark(x, y));
    let mut first = 0;
    for i in 0..=5 {
        first |= bit(8, i) << i;
    }
    first |= bit(8, 7) << 6 | bit(8, 8) << 7 | bit(7, 8) << 8;
    for i in 9..15 {
        first |= bit(14 - i, 8) << i;
    }
    let mut second = 0;
    for i in 0..8 {
        second |= bit(n - 1 - i, 8) << i;
    }
    for i in 8..15 {
        second |= bit(8, n - 15 + i) << i;
    }
    assert_eq!(first, second);
    let valid: Vec<usize> = (0..8usize)
        .map(|mask| {
            let mut rem = mask;
            for _ in 0..10 {
                rem = (rem << 1) ^ ((rem >> 9) * 0x537);
            }
            (mask << 10 | rem) ^ 0x5412
        })
        .collect();
    assert!(valid.contains(&first), "{first:#x}");
}

#[test]
fn the_same_text_always_gives_the_same_code() {
    let text = "http://10.0.0.2:7878/#code=654321";
    assert_eq!(encode(text), encode(text));
    assert_ne!(encode(text), encode("http://10.0.0.2:7878/#code=654322"));
}

/// Pinned after the pairing link below was decoded back to its text by a
/// separate QR reader (OpenCV), so a change to the encoder shows here.
#[test]
fn the_pairing_link_keeps_its_verified_shape() {
    use sha2::{Digest, Sha256};
    let code = encode("http://100.101.102.103:7878/#code=123456").unwrap();
    assert_eq!(code.size(), 29);
    let digest: String = Sha256::digest(rows(&code).join("\n").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(
        digest,
        "21d982675f155e92202c0500f61fb5ebe5781c5f2feab8117d7ef551aa6ff754"
    );
}
