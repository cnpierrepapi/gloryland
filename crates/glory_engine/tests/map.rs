//! Step 5 tests 1-3 (PLAN, drafted 28 Nov session 3): the grid, the land table and the straits.
//! The map file is built by `dataprep/build_map.py` from `sources/` (ETOPO 2022); see sources/SOURCES.md.

use glory_engine::map::{
    CELLS, COLS, MAP_FILE_SHA256, ROWS, cell, cell_at, map, map_bytes, row_col,
};
use glory_math::ONE;

/// Metres as engine fixed point.
fn m(x: i64) -> i128 {
    i128::from(x) * ONE
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Great-circle distance between two cell centres, in metres, in floats (reference for the test only).
fn reference_distance(a: u32, b: u32) -> f64 {
    let centre = |c: u32| {
        let (r, col) = row_col(c);
        (-89.75 + 0.5 * f64::from(r), -179.75 + 0.5 * f64::from(col))
    };
    let ((la1, lo1), (la2, lo2)) = (centre(a), centre(b));
    let (p1, p2, dl) = (la1.to_radians(), la2.to_radians(), (lo2 - lo1).to_radians());
    let c = p1.sin() * p2.sin() + p1.cos() * p2.cos() * dl.cos();
    6_371_008.8 * c.clamp(-1.0, 1.0).acos()
}

// ---- Test 1: the grid ----

#[test]
fn cell_ids_round_trip_and_longitude_wraps() {
    assert_eq!(CELLS, ROWS * COLS);
    for c in 0..CELLS {
        let (r, col) = row_col(c);
        assert_eq!(cell(r, col), c);
    }
    // Micro-degrees: the cell holding a point; +180 and -180 are the same meridian.
    assert_eq!(cell_at(-89_999_999, -179_999_999), 0);
    assert_eq!(cell_at(89_999_999, 179_999_999), CELLS - 1);
    assert_eq!(cell_at(0, 180_000_000), cell_at(0, -180_000_000));
    assert_eq!(row_col(cell_at(-1_577_878, 36_446_228)), (176, 432));
}

#[test]
fn neighbours_are_symmetric_with_whole_metre_distances() {
    let mp = map();
    for c in 0..CELLS {
        let ns = mp.neighbours(c);
        let (r, _) = row_col(c);
        let want = if r == 0 || r == ROWS - 1 { 5 } else { 8 };
        assert_eq!(ns.len(), want, "cell {c}");
        let mut last = (0u32, 0u32);
        for &(n, d) in &ns {
            assert!((d, n) >= last, "neighbours come in (distance, id) order");
            last = (d, n);
            let back = mp.neighbours(n);
            assert!(back.contains(&(c, d)), "{c} -> {n} ({d} m) is not mirrored");
        }
    }
    // Distances match the float reference to 1 m on a spread of rows.
    for r in [0, 1, 90, 179, 180, 300, 358, 359] {
        let c = cell(r, 10);
        for (n, d) in mp.neighbours(c) {
            let want = reference_distance(c, n);
            assert!(
                (f64::from(d) - want).abs() <= 1.0,
                "row {r}: {c}->{n} {d} m vs {want:.2} m"
            );
        }
    }
    // The wrap: the last column touches the first.
    assert!(
        mp.neighbours(cell(180, COLS - 1))
            .iter()
            .any(|&(n, _)| n == cell(180, 0))
    );
}

// ---- Test 2: the land table ----

#[test]
fn the_map_file_is_the_pinned_one() {
    assert_eq!(hex(&glory_math::sha256(map_bytes())), MAP_FILE_SHA256);
}

#[test]
fn land_never_grows_as_the_sea_rises() {
    let mp = map();
    for c in 0..CELLS {
        let mut prev = mp.land_points(c, m(-160));
        assert!((0..=900 * ONE).contains(&prev));
        for lv in -159..=30 {
            let now = mp.land_points(c, m(lv));
            assert!(now <= prev, "cell {c}: {} at {lv} m after {}", now, prev);
            prev = now;
        }
    }
}

#[test]
fn world_land_share_matches_the_data_prep_script() {
    // Printed by the data-prep side with the same row weights (the east-west cell width): an independent
    // implementation of the same sum.
    let mp = map();
    for (lv, want) in [(-45, 0.311_246_314_4), (-40, 0.309_049_806_8)] {
        let (mut land, mut all) = (0f64, 0f64);
        for c in 0..CELLS {
            let w = f64::from(mp.east_west_metres(row_col(c).0));
            land += mp.land_points(c, m(lv)) as f64 / ONE as f64 / 900.0 * w;
            all += w;
        }
        let got = land / all;
        assert!(
            (got - want).abs() < 1e-9,
            "{lv} m: engine {got:.10} vs data prep {want:.10}"
        );
    }
}

// ---- Test 3: the straits ----

fn start_sea() -> i128 {
    glory_engine::map::START_SEA_LEVEL
}

#[test]
fn bering_joins_asia_and_america_below_its_sill_only() {
    let mp = map();
    let asia = cell_at(65_500_000, 176_000_000); // Chukotka, inland
    let america = cell_at(64_500_000, -160_000_000); // Alaska, inland
    assert!(mp.walkable(asia, m(-50)) && mp.walkable(america, m(-50)));
    assert!(
        mp.connected(asia, america, m(-50)),
        "a land bridge at -50 m"
    );
    assert!(!mp.connected(asia, america, m(-40)), "open water at -40 m");
}

#[test]
fn bosporus_is_a_land_bridge_at_the_start() {
    let mp = map();
    let s = mp.strait("bosporus_dardanelles").unwrap();
    assert!(s.dry(start_sea()));
    for &c in &s.bridge {
        assert!(mp.walkable(c, start_sea()), "bridge cell {c}");
    }
    for w in s.bridge.windows(2) {
        assert!(
            mp.passable(w[0], w[1], start_sea()),
            "bridge step {} -> {}",
            w[0],
            w[1]
        );
    }
    // Above its sill the water cuts every crossing the data marks.
    assert!(!s.dry(m(-30)));
    for &(a, b) in &s.cuts {
        assert!(
            !mp.passable(a, b, m(-30)),
            "cut {a}-{b} still open at -30 m"
        );
    }
}

#[test]
fn bab_el_mandeb_and_lombok_stay_wet() {
    let mp = map();
    let bab = mp.strait("bab_el_mandeb").unwrap();
    for lv in -144..=20 {
        assert!(!bab.dry(m(lv)), "Bab-el-Mandeb dry at {lv} m");
    }
    assert!(bab.dry(m(-146)));
    let lombok = mp.strait("lombok_wallace").unwrap();
    for lv in -150..=20 {
        assert!(!lombok.dry(m(lv)), "Lombok dry at {lv} m");
    }
    assert_eq!(mp.straits().len(), 10);
}
