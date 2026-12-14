//! Shared replay format for the browser and projection cascade tests.
use std::fmt::Write;

use rand::{Rng, SeedableRng, TryRngCore};
use rand_chacha::ChaCha20Rng;

pub fn seeded_rng() -> ChaCha20Rng {
    let seed: [u8; 32] = match std::env::var("VEIL_CASCADE_SEED") {
        Ok(hex) => {
            assert!(
                hex.len() == 64 && hex.bytes().all(|c| c.is_ascii_hexdigit()),
                "VEIL_CASCADE_SEED must contain 64 hexadecimal digits"
            );
            std::array::from_fn(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap())
        }
        Err(std::env::VarError::NotPresent) => {
            let mut bytes = [0; 32];
            rand::rngs::OsRng
                .try_fill_bytes(&mut bytes)
                .expect("operating system entropy unavailable");
            bytes
        }
        Err(err) => panic!("invalid VEIL_CASCADE_SEED: {err}"),
    };
    let mut hex = String::with_capacity(64);
    for byte in seed {
        write!(hex, "{byte:02x}").unwrap();
    }
    eprintln!("VEIL_CASCADE_SEED={hex}");
    ChaCha20Rng::from_seed(seed)
}

pub fn canaries(rng: &mut ChaCha20Rng) -> [String; 2] {
    [
        format!("gym-orchid-{:032x}", rng.random::<u128>()),
        format!("gym-magnolia-{:032x}", rng.random::<u128>()),
    ]
}
