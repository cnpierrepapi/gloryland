//! Session 5 step 2: the runner's command line keeps the world, the log and the index bases exactly.

use glory_run::{init, load, preview, start_world, state, step, verify};
use std::fs;
use std::path::PathBuf;

fn fresh(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("glory_run_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

fn all(choice: &str, n: usize) -> String {
    (0..n)
        .map(|i| format!("{i}={choice}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// The index string of people `id` in a state JSON (the field after `"id":<id>,`).
fn index_in(json: &str, id: u32) -> String {
    let at = json
        .find(&format!("{{\"id\":{id},"))
        .expect("people in json");
    let rest = &json[at..];
    let k = rest.find("\"index\":\"").unwrap() + 9;
    rest[k..k + rest[k..].find('"').unwrap()].to_string()
}

#[test]
fn a_new_run_starts_every_index_at_exactly_100() {
    let d = fresh("init");
    let s = init(&d).unwrap();
    for id in 0..11 {
        assert_eq!(index_in(&s, id), "100.000000000000", "{s}");
    }
    assert!(s.contains("\"update\":0,\"year\":-300000"));
    // Kenya's start people holds one inland cell of about 3,090 km2 (step 1 measured 3,089.7).
    assert!(s.contains("\"land_km2\":3089,"), "{s}");
    assert!(init(&d).is_err(), "never overwrite a run");
    assert_eq!(
        start_world().constants.split_at,
        u64::MAX,
        "only leaders split"
    );
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn an_update_is_saved_and_the_whole_log_replays_to_it() {
    let d = fresh("step");
    init(&d).unwrap();
    let mut choices: Vec<String> = (0..11).map(|i| format!("{i}=HOLD")).collect();
    choices[0] = "0=EXPAND".into();
    choices[1] = "1=SPLIT".into();
    let s = step(&d, 5, &choices.join(",")).unwrap();
    assert!(s.contains("\"update\":1,\"year\":-299995"), "{s}");
    assert!(s.contains("\"kind\":\"expanded\",\"year\":-300000,\"people\":0"));
    assert!(s.contains("\"kind\":\"split\",\"year\":-300000,\"people\":1,\"new_people\":11"));
    // The next update must name the new people 11 too.
    assert!(
        step(&d, 5, &all("HOLD", 11)).is_err(),
        "people 11 must choose"
    );
    step(&d, 5, &all("EXPAND", 12)).unwrap();
    let v = verify(&d).unwrap();
    assert!(v.contains("\"ok\":true,\"update\":2"), "{v}");
    assert_eq!(load(&d).unwrap().world.year, -299_990);
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn bad_choices_are_refused_and_change_nothing() {
    let d = fresh("bad");
    init(&d).unwrap();
    let before = state(&d).unwrap();
    let ten = all("HOLD", 10);
    for bad in [
        ten.clone(),                            // people 10 missing
        format!("{ten},10=HOLD,10=HOLD"),       // twice
        format!("{},11=HOLD", all("HOLD", 11)), // unknown people
        format!("{ten},10=WANDER"),             // not on the menu
        format!("{ten},10"),                    // no choice
    ] {
        assert!(step(&d, 5, &bad).is_err(), "{bad}");
    }
    assert_eq!(state(&d).unwrap(), before);
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_split_leaves_the_keepers_index_flat_and_the_new_people_starts_at_100() {
    let d = fresh("flat");
    init(&d).unwrap();
    step(&d, 5, &all("EXPAND", 11)).unwrap(); // move off 100 first
    let before = state(&d).unwrap();
    let mut c: Vec<String> = (0..11).map(|i| format!("{i}=HOLD")).collect();
    c[4] = "4=SPLIT".into();
    let after = step(&d, 0, &c.join(",")).unwrap(); // zero years: only the split
    assert_ne!(index_in(&before, 4), "100.000000000000");
    assert_eq!(
        index_in(&after, 4),
        index_in(&before, 4),
        "flat at the split"
    );
    assert_eq!(index_in(&after, 11), "100.000000000000");
    assert!(verify(&d).is_ok());
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn preview_matches_what_the_update_then_does() {
    let d = fresh("preview");
    init(&d).unwrap();
    step(&d, 5, &all("EXPAND", 11)).unwrap();
    let p = preview(&d, 5).unwrap();
    // Everyone holds: each people lands on its HOLD preview.
    let d2 = fresh("preview2");
    fs::create_dir_all(&d2).unwrap();
    for f in ["start.bin", "world.bin", "log.txt", "bases.txt"] {
        fs::copy(d.join(f), d2.join(f)).unwrap();
    }
    let held = step(&d2, 5, &all("HOLD", 11)).unwrap();
    // Only people 6 expands: it lands on its EXPAND preview.
    let mut c: Vec<String> = (0..11).map(|i| format!("{i}=HOLD")).collect();
    c[6] = "6=EXPAND".into();
    let one = step(&d, 5, &c.join(",")).unwrap();
    for id in 0..11u32 {
        let row = &p[p.find(&format!("{{\"id\":{id},")).unwrap()..];
        let hold = &row[row.find("\"HOLD\":{\"index\":\"").unwrap() + 17..];
        let hold = &hold[..hold.find('"').unwrap()];
        assert_eq!(hold, index_in(&held, id), "people {id} HOLD");
        if id == 6 {
            let ex = &row[row.find("\"EXPAND\":{\"index\":\"").unwrap() + 19..];
            assert_eq!(&ex[..ex.find('"').unwrap()], index_in(&one, 6));
        }
    }
    fs::remove_dir_all(&d).unwrap();
    fs::remove_dir_all(&d2).unwrap();
}

#[test]
fn verify_catches_an_edited_log_or_bases() {
    let d = fresh("tamper");
    init(&d).unwrap();
    step(&d, 5, &all("EXPAND", 11)).unwrap();
    assert!(verify(&d).is_ok());
    let log = fs::read_to_string(d.join("log.txt")).unwrap();
    fs::write(
        d.join("log.txt"),
        log.replacen("choose 3 EXPAND", "choose 3 HOLD", 1),
    )
    .unwrap();
    assert!(verify(&d).is_err(), "a changed choice is caught");
    fs::write(d.join("log.txt"), &log).unwrap();
    let b = fs::read_to_string(d.join("bases.txt")).unwrap();
    let first = b.lines().next().unwrap().to_string();
    fs::write(
        d.join("bases.txt"),
        b.replacen(&first, &first.replacen('1', "2", 1), 1),
    )
    .unwrap();
    assert!(verify(&d).is_err(), "a changed base is caught");
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_split_reports_its_parts_and_the_world_id_is_the_start_fingerprint() {
    let d = fresh("splits");
    init(&d).unwrap();
    let mut c: Vec<String> = (0..11).map(|i| format!("{i}=HOLD")).collect();
    c[1] = "1=SPLIT".into();
    let s = step(&d, 5, &c.join(",")).unwrap();
    let start = fs::read(d.join("start.bin")).unwrap();
    let id: String = glory_math::sha256(&start)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert!(
        s.starts_with(&format!("{{\"world_id\":\"{id}\",")),
        "{}",
        &s[..120]
    );
    let at = s
        .find("\"splits\":[{\"people\":1,\"new_people\":11,")
        .expect("split listed");
    let sp = &s[at..];
    let hc = |key: &str| -> u64 {
        let k = sp.find(&format!("\"{key}\":{{\"headcount\":")).unwrap() + key.len() + 16;
        sp[k..k + sp[k..].find(',').unwrap()].parse().unwrap()
    };
    assert_eq!(
        hc("before"),
        612,
        "Olorgesailie's start size (step 1 measured 612)"
    );
    assert_eq!(
        hc("after") + hc("new"),
        hc("before"),
        "the split keeps everyone"
    );
    assert!(
        state(&d).unwrap().contains("\"splits\":[]"),
        "state alone lists no splits"
    );
    fs::remove_dir_all(&d).unwrap();
}
