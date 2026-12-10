//! Climb the VEIL tower. With no args, print the narrative tower (seed 0) bottom to top. With
//! `--sweep N`, climb every floor across N seeds and report the aggregate.

use veil_gym::{Verdict, climb, sweep, tower};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--sweep") {
        let n: u64 = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(100);
        let report = sweep(0..n);
        println!(
            "\n  VEIL Tower sweep: {} scenarios ({} seeds x {} floors)",
            report.scenarios,
            n,
            tower().len()
        );
        println!(
            "  cleared {}, residual {}, fell {}",
            report.cleared,
            report.residual,
            report.fell.len()
        );
        for (floor, seed, why) in &report.fell {
            println!("    FELL floor {floor} at seed {seed}: {why}");
        }
        if report.fell.is_empty() {
            println!("  No floor fell at any seed. The guarantees held across every example.\n");
        } else {
            std::process::exit(1);
        }
        return;
    }

    let results = climb();
    let blurbs: std::collections::HashMap<u32, &str> =
        tower().iter().map(|f| (f.n, f.blurb)).collect();
    println!("\n              THE VEIL TOWER\n");
    for (n, name, stars, verdict) in results.iter().rev() {
        let (mark, detail) = match verdict {
            Verdict::Cleared(d) => ("  cleared", d),
            Verdict::Residual(d) => ("  residual", d),
            Verdict::Fell(d) => ("  FELL", d),
        };
        let s: String = "*".repeat(usize::from(*stars));
        println!("  floor {n:>2}  {name:<18} {s:<5} {mark}");
        println!("           {}", blurbs.get(n).copied().unwrap_or(""));
        println!("           -> {detail}\n");
    }
    let cleared = results
        .iter()
        .filter(|(.., v)| matches!(v, Verdict::Cleared(_)))
        .count();
    let residual = results
        .iter()
        .filter(|(.., v)| matches!(v, Verdict::Residual(_)))
        .count();
    if let Some((n, ..)) = results.iter().find(|(.., v)| matches!(v, Verdict::Fell(_))) {
        println!("  The climb ended at floor {n}. A guarantee broke; see the FELL floor.\n");
        std::process::exit(1);
    }
    println!(
        "  Summit reached: {cleared} cleared, {residual} boss floors survived with their residual named. Try --sweep 200.\n"
    );
}
