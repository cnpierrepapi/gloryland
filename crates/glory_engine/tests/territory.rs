//! Step 5 tests 4-7 and 10 (PLAN, drafted 28 Nov session 3): peoples on the map.

use glory_engine::map::{START_SEA_LEVEL, cell, cell_at, map, row_col};
use glory_engine::people::{Constants, People};
use glory_engine::sites::{START_SITES, home_cell};
use glory_engine::world::{Event, FlatFood, FoodLaw, World, WorldError};
use glory_math::ONE;
use std::collections::BTreeSet;

/// Every territory rule at once: sorted, unique, all walkable land, 8-connected through passable steps,
/// home inside for the living, and no cell in two territories.
fn assert_territories_valid(w: &World) {
    let mp = map();
    let mut taken = BTreeSet::new();
    for (p, t) in w.peoples.iter().zip(&w.territories) {
        assert!(
            t.cells.windows(2).all(|x| x[0] < x[1]),
            "people {}: cells sorted and unique",
            p.id
        );
        if !p.is_alive() {
            assert!(
                t.cells.is_empty(),
                "people {}: gone peoples hold no land",
                p.id
            );
            continue;
        }
        assert!(
            t.cells.binary_search(&t.home).is_ok(),
            "people {}: home inside",
            p.id
        );
        for &c in &t.cells {
            assert!(
                mp.walkable(c, w.sea_level),
                "people {}: cell {c} is land",
                p.id
            );
            assert!(taken.insert(c), "cell {c} is in two territories");
        }
        // 8-connected through passable steps, starting from home.
        let mut seen = BTreeSet::from([t.home]);
        let mut stack = vec![t.home];
        while let Some(c) = stack.pop() {
            for (n, _) in mp.neighbours(c) {
                if t.cells.binary_search(&n).is_ok()
                    && mp.passable(c, n, w.sea_level)
                    && seen.insert(n)
                {
                    stack.push(n);
                }
            }
        }
        assert_eq!(
            seen.len(),
            t.cells.len(),
            "people {}: territory in one piece",
            p.id
        );
    }
}

/// Inland Kenya, around Olorgesailie: land at any sea level for dc up to 5 (36.25-39.25 E).
fn kenya(dc: u32) -> u32 {
    let (r, c) = row_col(cell_at(-1_577_878, 36_446_228));
    cell(r, c + dc)
}

// ---- Test 4: the start peoples ----

#[test]
fn start_peoples_sit_on_their_sites_on_land() {
    let c = Constants::main_world();
    let mp = map();
    let mut homes = Vec::new();
    let mut moved = Vec::new();
    for s in &START_SITES {
        let site_cell = cell_at(s.lat, s.lon);
        let home =
            home_cell(s, START_SEA_LEVEL).unwrap_or_else(|| panic!("{}: no land near", s.people));
        if home == site_cell {
            assert!(mp.walkable(home, START_SEA_LEVEL));
        } else {
            // Only when the site's own cell is mostly sea, and then its nearest walkable neighbour.
            assert!(!mp.walkable(site_cell, START_SEA_LEVEL), "{}", s.people);
            let want = mp
                .neighbours(site_cell)
                .into_iter()
                .find(|&(n, _)| mp.walkable(n, START_SEA_LEVEL))
                .unwrap()
                .0;
            assert_eq!(home, want, "{}", s.people);
            moved.push(s.people);
        }
        homes.push(home);
    }
    // Measured 28 Nov: only Qesem Cave's cell is mostly sea at the start sea level.
    assert_eq!(moved, vec!["qesem"]);
    let peoples = (0u32..)
        .zip(&START_SITES)
        .map(|(id, _)| People::stationary(id, 500, &c))
        .collect();
    let w = World::new(peoples, &homes, c, START_SEA_LEVEL).unwrap();
    assert_eq!(START_SITES.len(), 11);
    for (h, t) in homes.iter().zip(&w.territories) {
        assert_eq!(t.home, *h);
    }
    assert_territories_valid(&w);
}

#[test]
fn a_home_in_the_sea_or_a_shared_home_is_refused() {
    let c = Constants::main_world();
    let sea = cell_at(0, -140_000_000); // mid Pacific
    let one = |id| vec![People::stationary(id, 100, &c)];
    assert_eq!(
        World::new(one(0), &[sea], c.clone(), START_SEA_LEVEL),
        Err(WorldError::NotLand(sea))
    );
    let two = vec![
        People::stationary(0, 100, &c),
        People::stationary(1, 100, &c),
    ];
    assert_eq!(
        World::new(two, &[kenya(0), kenya(0)], c, START_SEA_LEVEL),
        Err(WorldError::CellTaken(kenya(0)))
    );
}

// ---- Test 5: splits ----

#[test]
fn a_split_takes_the_nearest_free_land_by_the_public_rule() {
    let c = Constants {
        split_at: 1_000,
        ..Constants::main_world()
    };
    let home = kenya(0);
    let run = || {
        let mut w = World::new(
            vec![People::stationary(0, 1_200, &c)],
            &[home],
            c.clone(),
            START_SEA_LEVEL,
        )
        .unwrap();
        let ev = w.advance_years(1, &FlatFood(ONE));
        (w, ev)
    };
    let (w, ev) = run();
    // The rule: the parent's home first; its free walkable neighbours by (distance, cell id).
    let want = map()
        .neighbours(home)
        .into_iter()
        .find(|&(n, _)| {
            map().walkable(n, START_SEA_LEVEL) && map().passable(home, n, START_SEA_LEVEL)
        })
        .unwrap()
        .0;
    assert_eq!(
        ev,
        vec![Event::Split {
            year: glory_engine::START_YEAR,
            from: 0,
            new_people: 1,
            home: want
        }]
    );
    assert_eq!(w.territories[1].cells, vec![want]);
    assert_eq!(
        w.territories[0].cells,
        vec![home],
        "the parent keeps its land"
    );
    assert_territories_valid(&w);
    // Same inputs, same cells, every run.
    assert_eq!(run().0.to_bytes(), w.to_bytes());
}

#[test]
fn a_split_with_no_free_land_is_refused_and_logged_once() {
    let c = Constants {
        split_at: 1_000,
        ..Constants::main_world()
    };
    let home = kenya(4);
    let ring: Vec<u32> = map()
        .neighbours(home)
        .into_iter()
        .map(|(n, _)| n)
        .filter(|&n| map().walkable(n, START_SEA_LEVEL))
        .collect();
    assert_eq!(ring.len(), 8, "inland Kenya: all eight neighbours are land");
    let mut peoples = vec![People::stationary(0, 1_200, &c)];
    let mut homes = vec![home];
    for (i, &n) in (1u32..).zip(&ring) {
        peoples.push(People::stationary(i, 20, &c));
        homes.push(n);
    }
    let mut w = World::new(peoples, &homes, c, START_SEA_LEVEL).unwrap();
    let ev = w.advance_years(5, &FlatFood(ONE));
    let blocked: Vec<&Event> = ev
        .iter()
        .filter(|e| matches!(e, Event::SplitBlocked { people: 0, .. }))
        .collect();
    assert_eq!(
        blocked.len(),
        1,
        "logged when it starts, not every year: {ev:?}"
    );
    assert!(!ev.iter().any(|e| matches!(e, Event::Split { .. })));
    assert!(w.peoples[0].split_blocked);
    assert_eq!(w.peoples.len(), 9, "nobody new appeared");
    assert_territories_valid(&w);
}

// ---- Test 6: merges ----

#[test]
fn merges_need_touching_territories_and_join_the_land() {
    let c = Constants::main_world();
    let mk = |homes: &[u32]| {
        let peoples = (0u32..)
            .zip(homes)
            .map(|(id, _)| People::stationary(id, 200, &c))
            .collect();
        World::new(peoples, homes, c.clone(), START_SEA_LEVEL).unwrap()
    };
    let mut far = mk(&[kenya(0), kenya(5)]);
    assert_eq!(
        far.merge(0, 1),
        Err(WorldError::NotTouching { into: 0, from: 1 })
    );
    let mut near = mk(&[kenya(0), kenya(1)]);
    let before = near.headcount();
    near.merge(0, 1).unwrap();
    assert_eq!(near.territories[0].cells, vec![kenya(0), kenya(1)]);
    assert_eq!(
        near.territories[0].home,
        kenya(0),
        "the keeper's home stays"
    );
    assert!(near.territories[1].cells.is_empty());
    assert_eq!(near.headcount(), before, "nobody appears or vanishes");
    assert_territories_valid(&near);
}

// ---- Test 7: merged and extinct are separate ----

#[test]
fn merged_and_extinct_are_separate_flags() {
    let c = Constants::main_world();
    let peoples = vec![
        People::stationary(0, 200, &c),
        People::stationary(1, 200, &c),
        People::stationary(2, 30, &c),
    ];
    let mut w = World::new(peoples, &[kenya(0), kenya(1), kenya(5)], c, START_SEA_LEVEL).unwrap();
    w.merge(0, 1).unwrap();
    assert_eq!(w.peoples[1].merged_into, Some(0));
    assert!(!w.peoples[1].extinct, "a merged people did not die out");
    assert!(!w.peoples[1].is_alive());

    // Starve only people 2.
    struct Starve;
    impl FoodLaw for Starve {
        fn food(&self, _w: &World, people: u32, _y: i64) -> i128 {
            if people == 2 { 3 * ONE / 10 } else { ONE }
        }
    }
    let ev = w.advance_years(300, &Starve);
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(e, Event::Extinct { people: 2, .. }))
            .count(),
        1,
        "people 2 dies out, reported once"
    );
    assert!(w.peoples[2].extinct);
    assert_eq!(
        w.peoples[2].merged_into, None,
        "an extinct people was not merged"
    );
    assert!(
        w.territories[2].cells.is_empty(),
        "the dead free their land"
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e, Event::Extinct { people: 1, .. })),
        "the merged people is never reported extinct"
    );
    assert_territories_valid(&w);
    // Both survive the snapshot bytes.
    assert_eq!(World::from_bytes(&w.to_bytes()).unwrap(), w);
}

// ---- Test 10: food takes the place ----

#[test]
fn food_reads_the_place() {
    // A food law that depends on where a people lives: more food north of the equator row.
    struct ByPlace;
    impl FoodLaw for ByPlace {
        fn food(&self, w: &World, people: u32, _y: i64) -> i128 {
            let home = w.territories[usize::try_from(people).unwrap()].home;
            if row_col(home).0 >= 180 {
                13 * ONE / 10
            } else {
                7 * ONE / 10
            }
        }
    }
    let c = Constants {
        split_at: u64::MAX,
        ..Constants::main_world()
    };
    let north = cell_at(31_855_000, -8_872_500); // Jebel Irhoud
    let south = kenya(0);
    let mk = || {
        World::new(
            vec![
                People::stationary(0, 500, &c),
                People::stationary(1, 500, &c),
            ],
            &[north, south],
            c.clone(),
            START_SEA_LEVEL,
        )
        .unwrap()
    };
    let mut flat = mk();
    flat.advance_years(50, &FlatFood(ONE));
    assert_eq!(
        flat.peoples[0].headcount(),
        flat.peoples[1].headcount(),
        "flat food: the place makes no difference"
    );
    let mut placed = mk();
    placed.advance_years(50, &ByPlace);
    assert!(
        placed.peoples[0].headcount() > placed.peoples[1].headcount(),
        "the northern people eats better and grows"
    );
}
