//! PLAN test 3 (scan half) and test 2 (scope): the source code itself is checked.
//! - Law code may not use decimal maths, randomness, the clock, or unordered maps.
//! - This repo may not contain money code (his order, 27 Nov: engine and feed only).

use std::fs;
use std::path::{Path, PathBuf};

/// Words that would let the same input give a different world.
const NOT_IN_LAW_CODE: &[&str] = &[
    "f32",
    "f64",
    "rand",
    "thread_rng",
    "getrandom",
    "SystemTime",
    "Instant",
    "HashMap",
    "HashSet",
    "RandomState",
];

/// Words that would mean perps or market code crept in.
const NOT_IN_THIS_REPO: &[&str] = &[
    "pot",
    "pots",
    "fee",
    "fees",
    "payout",
    "payouts",
    "claim",
    "claims",
    "leverage",
    "deposit",
    "deposits",
    "position",
    "positions",
    "perp",
    "perps",
    "faucet",
    "lamports",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "target" && name != ".git" {
                files(&path, exts, out);
            }
        } else if exts.iter().any(|e| name.ends_with(e)) {
            out.push(path);
        }
    }
}

/// Every identifier-like word in `text`, with its line number.
fn words(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        for w in line.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if !w.is_empty() {
                out.push((i + 1, w.to_string()));
            }
        }
    }
    out
}

fn find(text: &str, banned: &[&str]) -> Vec<String> {
    words(text)
        .into_iter()
        .filter(|(_, w)| {
            banned.contains(&w.as_str()) || banned.contains(&w.to_lowercase().as_str())
        })
        .map(|(l, w)| format!("line {l}: {w}"))
        .collect()
}

#[test]
fn the_scanner_catches_planted_code() {
    let planted = "let x: f64 = 1.0;\nlet r = rand::thread_rng();\nlet m: HashMap<u8,u8>;\nlet t = SystemTime::now();";
    assert_eq!(find(planted, NOT_IN_LAW_CODE).len(), 5);
    let money = "fn claim_payout(pot: &mut Pot, fee: u64) {}";
    assert_eq!(
        find(money, NOT_IN_THIS_REPO).len(),
        3,
        "claim_payout is one word; pot, Pot, fee"
    );
    assert!(
        find("let potato = position_of_camp;", NOT_IN_THIS_REPO).is_empty(),
        "whole words only"
    );
}

#[test]
fn law_code_has_no_dice_no_clock_no_floats_no_unordered_maps() {
    let mut srcs = Vec::new();
    for krate in ["glory_math", "glory_index", "glory_engine"] {
        files(
            &repo_root().join("crates").join(krate).join("src"),
            &[".rs"],
            &mut srcs,
        );
    }
    assert!(srcs.len() >= 7, "scanner found too few files: {srcs:?}");
    let mut hits = Vec::new();
    for f in &srcs {
        for h in find(&fs::read_to_string(f).unwrap(), NOT_IN_LAW_CODE) {
            hits.push(format!("{}: {h}", f.display()));
        }
    }
    assert!(
        hits.is_empty(),
        "law code must stay deterministic:\n{}",
        hits.join("\n")
    );
}

#[test]
fn this_repo_has_no_money_code() {
    let mut all = Vec::new();
    files(&repo_root(), &[".rs", ".toml"], &mut all);
    let me = Path::new(file!()).file_name().unwrap().to_owned();
    let mut hits = Vec::new();
    for f in all.iter().filter(|f| f.file_name().unwrap() != me) {
        for h in find(&fs::read_to_string(f).unwrap(), NOT_IN_THIS_REPO) {
            hits.push(format!("{}: {h}", f.display()));
        }
    }
    assert!(
        hits.is_empty(),
        "engine and feed only, no money code:\n{}",
        hits.join("\n")
    );
}
