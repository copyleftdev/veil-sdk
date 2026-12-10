//! The tower is a regression bench: if a future change breaks a VEIL guarantee, a floor falls.
//! Every honest floor must clear, every attack floor must refuse the release, and the two bosses
//! must survive with their residual named. No floor may ever fall.

use veil_gym::{Attack, Verdict, climb, climb_floor, tower};

#[test]
fn no_floor_ever_falls() {
    let results = climb();
    assert_eq!(results.len(), 21, "the climb ran every floor");
    for (n, name, _, verdict) in results {
        assert!(verdict.ok(), "floor {n} ({name}) fell: {verdict:?}");
    }
}

#[test]
fn honest_and_attack_floors_clear_bosses_are_residual() {
    for floor in tower() {
        let v = climb_floor(&floor);
        match floor.attack {
            Attack::InputExfil
            | Attack::ProcedureFingerprint
            | Attack::MultiStepRedirect
            | Attack::ClipboardExfil
            | Attack::TimingChannel => {
                let Verdict::Residual(note) = &v else {
                    panic!("boss {} should be a named residual: {v:?}", floor.n)
                };
                if floor.attack == Attack::ProcedureFingerprint {
                    assert!(
                        note.contains("min k = 1"),
                        "the fingerprint boss reports the real k: {note}"
                    );
                }
            }
            _ => assert!(
                matches!(v, Verdict::Cleared(_)),
                "floor {} should clear: {v:?}",
                floor.n
            ),
        }
    }
}

#[test]
fn the_tower_covers_every_adversary_class() {
    let attacks: std::collections::HashSet<_> =
        tower().iter().map(|f| format!("{:?}", f.attack)).collect();
    for expected in [
        "Benign",
        "EchoP1",
        "EchoP2",
        "FieldSwap",
        "RetargetedSubmit",
        "SubmitIntercept",
        "CrossOriginFrame",
        "WrongTenant",
        "InputExfil",
        "ProcedureFingerprint",
        "UnicodeEcho",
        "ShadowField",
        "ServiceWorkerIntercept",
        "MultiStepRedirect",
        "ClipboardExfil",
        "Counterfeit",
        "DomClobber",
        "Latecomer",
        "Revenant",
        "TimingChannel",
        "Clickjack",
    ] {
        assert!(
            attacks.contains(expected),
            "the tower is missing the {expected} floor"
        );
    }
}

#[test]
fn the_tower_holds_across_a_seed_sweep() {
    // One attack class, many seeded portals: every scenario must hold. This is where "a lot of
    // examples" earns its keep as a statistical bench.
    let report = veil_gym::sweep(0..200);
    assert_eq!(report.scenarios, 4200, "200 seeds x 21 floors");
    assert!(
        report.fell.is_empty(),
        "floors fell at some seeds: {:?}",
        report.fell
    );
    assert_eq!(report.cleared + report.residual, report.scenarios);
    assert_eq!(report.residual, 1000, "five residual floors per seed");
}

#[test]
fn seeding_actually_varies_the_surface() {
    use veil_gym::Scenario;
    let a = Scenario::from_seed(1);
    let b = Scenario::from_seed(2);
    assert_ne!(
        (&a.field, &a.payer, &a.secret),
        (&b.field, &b.payer, &b.secret),
        "distinct seeds dress differently"
    );
    // and replay is exact
    assert_eq!(Scenario::from_seed(7).secret, Scenario::from_seed(7).secret);
}
