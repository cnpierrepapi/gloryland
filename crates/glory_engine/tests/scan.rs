//! PLAN test 3 (scan half) and test 2 (scope): the source code itself is checked.
//! - Law code may not use decimal maths, randomness, the clock, or unordered maps.
//! - This repo may not contain money code (his order, 27 Nov: engine and feed only), except under the
//!   top-level `plugins/` folder, where the market plug-in lives (his one-repo call, 28 Nov).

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

/// Every file under `dir` ending in one of `exts`, leaving out `target`, `.git` and the exact
/// folders in `skip`.
fn files(dir: &Path, exts: &[&str], skip: &[PathBuf], out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        if path.is_dir() {
            if name != "target" && name != ".git" && !skip.contains(&path) {
                files(&path, exts, skip, out);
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
            &[],
            &mut srcs,
        );
    }
    assert!(srcs.len() >= 7, "scanner found too few files: {srcs:?}");
    // The feed program runs the index on-chain, so it is law code too (session 5). It is written in
    // step 3; from then on its source must be here (the count below says how many files were read).
    let feed = repo_root().join("programs/glory_feed/src");
    if feed.is_dir() {
        files(&feed, &[".rs"], &[], &mut srcs);
    }
    println!("law files scanned: {}", srcs.len());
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

/// Money words in every `.rs` and `.toml` file under `root` (this file excepted), skipping only the
/// top-level `plugins/` folder, where the market plug-in lives (his one-repo call, 28 Nov).
fn money_hits(root: &Path) -> Vec<String> {
    let mut all = Vec::new();
    files(root, &[".rs", ".toml"], &[root.join("plugins")], &mut all);
    let me = Path::new(file!()).file_name().unwrap().to_owned();
    let mut hits = Vec::new();
    for f in all.iter().filter(|f| f.file_name().unwrap() != me) {
        for h in find(&fs::read_to_string(f).unwrap(), NOT_IN_THIS_REPO) {
            hits.push(format!("{}: {h}", f.display()));
        }
    }
    hits
}

/// His one-repo call (28 Nov): the market plug-in lives in the top-level `plugins/` folder, and that
/// folder is the only place the money scan skips. A planted word anywhere else is still caught,
/// including a folder named `plugins` deeper down.
#[test]
fn money_scan_skips_only_the_top_level_plugins_folder() {
    let root = std::env::temp_dir().join(format!("glory_scan_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let plant = |rel: &str, text: &str| {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    plant("crates/x/src/lib.rs", "fn a(fee: u64) {}");
    plant("programs/glory_feed/src/lib.rs", "struct Payout;");
    plant("runner/Cargo.toml", "name = \"pot\"");
    plant("deep/plugins/x.rs", "let claim = 1;");
    plant(
        "plugins/market/program/src/lib.rs",
        "fn c(pot: u64, fee: u64) {}",
    );
    let hits = money_hits(&root);
    fs::remove_dir_all(&root).unwrap();
    for caught in [
        "crates/x/src/lib.rs",
        "programs/glory_feed/src/lib.rs",
        "runner/Cargo.toml",
        "deep/plugins/x.rs",
    ] {
        assert!(
            hits.iter().any(|h| h.contains(caught)),
            "{caught} must be caught: {hits:#?}"
        );
    }
    assert_eq!(
        hits.len(),
        4,
        "only the top-level plugins/ is skipped: {hits:#?}"
    );
}

#[test]
fn this_repo_has_no_money_code() {
    let hits = money_hits(&repo_root());
    assert!(
        hits.is_empty(),
        "engine and feed only, no money code:\n{}",
        hits.join("\n")
    );
}
