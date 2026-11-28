//! The start peoples' home sites (sources/START_STATE.md, "Start peoples"). Coordinates in millionths
//! of a degree, north and east positive, as printed in each site's English Wikipedia page header
//! (read 28 Nov 2026). Rising Star and Ngandong print no coordinates; theirs are the page's own map
//! link and are marked "verify" in START_STATE. At 0.5 degree cells (about 55 km), a few km either
//! way does not move a home cell. Headcounts are not here: they come from the food law (step 6).

use crate::map::{cell_at, map};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    /// The people's working ID (START_STATE).
    pub people: &'static str,
    pub place: &'static str,
    pub lat: i64,
    pub lon: i64,
}

pub const START_SITES: [Site; 11] = [
    Site {
        people: "sapiens_north",
        place: "Jebel Irhoud, Morocco",
        lat: 31_855_000,
        lon: -8_872_500,
    },
    Site {
        people: "sapiens_east",
        place: "Olorgesailie, Kenya",
        lat: -1_577_878,
        lon: 36_446_228,
    },
    Site {
        people: "sapiens_south",
        place: "Florisbad, South Africa",
        lat: -28_767_000,
        lon: 26_067_000,
    },
    Site {
        people: "kabwe",
        place: "Broken Hill (Kabwe), Zambia",
        lat: -14_460_000,
        lon: 28_426_000,
    },
    Site {
        people: "naledi",
        place: "Rising Star Cave, South Africa",
        lat: -26_020_356,
        lon: 27_709_232,
    },
    Site {
        people: "neanderthal_early",
        place: "Steinheim an der Murr, Germany",
        lat: 48_968_330,
        lon: 9_276_110,
    },
    Site {
        people: "qesem",
        place: "Qesem Cave, Israel",
        lat: 32_110_000,
        lon: 34_980_000,
    },
    Site {
        people: "east_asia",
        place: "Hualong Cave (Hualongdong), Anhui, China",
        lat: 30_063_400,
        lon: 116_565_400,
    },
    Site {
        people: "java_erectus",
        place: "Ngandong, Solo River, Java",
        lat: -7_348_652,
        lon: 111_425_767,
    },
    Site {
        people: "flores",
        place: "Mata Menge, Flores",
        lat: -8_691_940,
        lon: 121_095_280,
    },
    Site {
        people: "luzon",
        place: "Callao Cave, Luzon",
        lat: 17_703_261,
        lon: 121_823_750,
    },
];

/// The home cell for a site at this sea level (public rule, step 5): the cell holding the site if it is
/// walkable; otherwise its nearest walkable neighbour, by (distance, cell id), the split rule's order. A
/// coastal site can sit in a cell that is mostly sea (Qesem Cave: about 12 km inland, but its cell is
/// mostly Mediterranean). `None` if neither the cell nor any neighbour is land.
pub fn home_cell(site: &Site, sea_level: i128) -> Option<u32> {
    let mp = map();
    let c = cell_at(site.lat, site.lon);
    if mp.walkable(c, sea_level) {
        return Some(c);
    }
    mp.neighbours(c)
        .into_iter()
        .map(|(n, _)| n)
        .find(|&n| mp.walkable(n, sea_level))
}
