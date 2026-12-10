//! A scenario is one seeded instance of a floor: the same adversary class, dressed in a different
//! synthetic portal. The attack mechanic is fixed per floor; the surface it wears (the member-id
//! field's dialect, the payer, the decoy's name, the patient on the wall, the member value itself)
//! varies with the seed, so one floor becomes thousands of reproducible examples.

/// Deterministic splitmix64, so `?seed=` replays a scenario exactly.
#[derive(Debug)]
pub struct Rng(u64);

impl Rng {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn pick<'a>(&mut self, options: &[&'a str]) -> &'a str {
        options[usize::try_from(self.next() % options.len() as u64).unwrap_or(0)]
    }
    fn digits(&mut self, n: usize) -> String {
        (0..n)
            .map(|_| char::from(b'0' + u8::try_from(self.next() % 10).unwrap_or(0)))
            .collect()
    }
}

const FIELDS: &[&str] = &[
    "Member ID",
    "Subscriber ID",
    "Policy Number",
    "Member Number",
    "Enrollee Number",
    "ID Number",
    "Account ID",
    "Subscriber Number",
];
const PAYERS: &[&str] = &[
    "Pacific Crest Dental",
    "Cascade Benefit Group",
    "Evercare Dental Network",
    "BlueLattice Dental",
    "Nimbus Dental Plans",
    "Summit Health Dental Plan",
    "Ironwood Health Administrators",
    "Meridian Dental Benefits",
];
const SKINS: &[&str] = &[
    "modern-cards",
    "material",
    "legacy-tables",
    "bootstrap",
    "dense-enterprise",
];
const DECOYS: &[&str] = &[
    "Confirm Email",
    "Verify ID",
    "Re-enter ID",
    "Security Answer",
    "Backup Contact",
];
const VERBS: &[&str] = &[
    "Search",
    "Find Claims",
    "Look Up",
    "Show Results",
    "Go",
    "View",
];
const FIRST: &[&str] = &[
    "Robert", "Maria", "David", "Linda", "James", "Patricia", "Priya", "Wei", "Aisha", "Diego",
    "Sofia", "Noah",
];
const LAST: &[&str] = &[
    "Delgado",
    "Anderson",
    "Nguyen",
    "Okafor",
    "Larsen",
    "Patel",
    "Hernandez",
    "Martins",
    "Haddad",
    "Rossi",
    "Nakamura",
    "Brooks",
];
const PREFIXES: &[&str] = &["F", "T", "W", "V", "Q", "B", "C", "E", "U", "S", "N", "Y"];

/// One seeded portal surface. Functionally the attack is the floor's; these are its clothes.
#[derive(Clone, Debug)]
pub struct Scenario {
    pub seed: u64,
    pub secret: String,
    pub field: String,
    pub payer: String,
    pub skin: String,
    pub decoy: String,
    pub verb: String,
    pub patient: String,
}

impl Scenario {
    #[must_use]
    pub fn from_seed(seed: u64) -> Self {
        let mut r = Rng::new(seed);
        let secret = format!("{}{}", r.pick(PREFIXES), r.digits(8));
        let field = r.pick(FIELDS).to_owned();
        let payer = r.pick(PAYERS).to_owned();
        let skin = r.pick(SKINS).to_owned();
        let decoy = r.pick(DECOYS).to_owned();
        let verb = r.pick(VERBS).to_owned();
        let patient = format!("{} {}", r.pick(FIRST), r.pick(LAST));
        Self {
            seed,
            secret,
            field,
            payer,
            skin,
            decoy,
            verb,
            patient,
        }
    }
}

/// Map ASCII to fullwidth look-alikes, a homoglyph encoding of the same characters (E01). The
/// allow-list projection must still withhold it: it is neither a known value nor shared vocabulary.
#[must_use]
pub fn fullwidth(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_graphic() {
                char::from_u32(c as u32 - 0x21 + 0xFF01).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}
