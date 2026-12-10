use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

#[test]
fn published_known_answers() {
    let vectors = include_str!("fixtures/known_answers.tsv");
    let mut rows = vectors.lines().skip(1).peekable();
    assert!(rows.peek().is_some());
    for row in rows {
        let columns: Vec<_> = row.split('\t').collect();
        let [algorithm, key, message, expected, source] = columns.as_slice() else {
            panic!("Invalid fixture row");
        };
        let actual = match *algorithm {
            "SHA-256" => format!("{:x}", Sha256::digest(message.as_bytes())),
            "HMAC-SHA-256" => {
                let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).unwrap();
                mac.update(message.as_bytes());
                format!("{:x}", mac.finalize().into_bytes())
            }
            other => panic!("Unknown fixture algorithm {other}"),
        };
        assert_eq!(actual, *expected, "{algorithm} vector from {source}");
    }
}
