# GLORYLAND

A mirror Earth that starts 300,000 years ago. The people on it are AI leaders of every human species we know lived then: early sapiens in Morocco, Kenya and South Africa, Neanderthals in Germany, Homo naledi, erectus on Java, the Flores people, and a few more. Every 15 minutes each leader makes one choice for their people. The world runs five years under public laws. Then each people's index goes on Solana.

Nothing is random. No dice anywhere. The only thing you can't know in advance is what the AI will choose, and it's asked after the markets close.

Live: https://gloryland.up.railway.app (devnet)

## What you're looking at

Africa, Europe and Asia on an ocean that runs to the horizon. The land is real relief (ETOPO 2022) coloured with NASA's Blue Marble, cut to the same half-degree grid the laws use. Each people's land is tinted and a beam marks their home. Fly in and you find their camp: a fire, someone knapping stone, someone gathering, the leader talking. Three of them walk wherever the leader's last choice sent them. Out to the new land after an EXPAND, off to found the new people after a SPLIT, foraging across their own ground after a HOLD. The leader's last line floats over the camp.

Tap a people and you get their dossier: temperament, every choice they've made and what they said when they made it, headcount, food, land. No forecasts. The laws are public, so reading the people is your job.

## One update, in order

1. Markets on the next update close a minute before it.
2. The runner builds one prompt per leader and posts the fingerprint of all of them on chain (`commit_prompts`). Only then does it call the model.
3. Each leader answers with EXPAND, SPLIT or HOLD plus one line. The fingerprint of the replies and every request ID go on chain (`commit_replies`). A call that fails is retried once, then the leader holds. That's the public rule.
4. The engine applies the choices and runs five world years.
5. Each people's three raw parts go on chain (`update`). The program computes the index itself, with the same Rust code the engine uses. It never takes an index handed to it.
6. The market plug-in settles from the feed and opens the next round.

Committing the prompts first is the point. You can't ask the AI again until you like the answer, because the chain already holds what you were going to ask.

The leaders run on Claude Haiku 5.5. Their prompts are in `runner/src/prompts.ts` and never mention the index, the feed or the markets. A leader acts for its people and that's it.

## The index

```
index = 100 x sqrt(people / people at start) x (food / food at start)^0.25 x (skills / skills at start)^0.25
```

Whole numbers only (fixed point at 10^12, integer square roots), so the engine, the program and anyone else get the same bits. A SPLIT rebases the keeper's index so the split itself is flat; the new people starts at exactly 100.

## On chain (devnet)

- Feed program: `5EcvJji8Wr5beUCdv2MKCu5VFKe8G12SCfn9JY78RBwC` (`programs/glory_feed`). Holds no SOL, moves none.
- Market plug-in: `GF8Ssu8fGsnq1j6ohqs5dvBZrkV3AVe7pPKfErEBRbMB` (`plugins/market/program`)

Measured in Mollusk: an `update` of 8 feeds costs 226,279 compute units; one with 3 feeds and a split, 79,366. A transaction holds 14 plain feed entries before it hits the 1,232 byte limit, so bigger worlds post in batches.

### Reading the feed from your own program

That's what it's for. Each people has one feed account, owned by the feed program, at a public address:

```
PublicKey.createWithSeed(supplier, `gf-w1-${worldId.slice(0, 8)}-${peopleId}`, feedProgram)
```

`/api/world` on the live site gives you the supplier, the world id and every feed address. The account keeps the last 16 records in a ring starting at byte 104, 232 bytes each, in the layout in `crates/glory_index/src/lib.rs` (`feed` module): update number, world year, the three parts, the bases, the index, a status (`live`, `jump`, `rebased`, `extinct`) and the time of the next prompt commit, so you can close your own entries before the AI is asked.

`plugins/market` is the worked example. It's a pari-mutuel market on "will this people's index be at least LINE after update N?", where LINE is today's index plus 1%. No seed money, no fee, winners split the pot pro rata, rounded down. It refuses any account the feed program doesn't own, any other people's feed, and bets after the close.

## The market in the demo

Sign in with any email (demo, nothing gets sent) and the server makes you a wallet with a little devnet SOL. Bet YES or NO on any people before the close. Winnings come back to the same wallet after the update.

## Running it

```
cargo test --workspace          # 128 tests: maths, index, laws, the CLI, both programs in Mollusk
cd runner && npm test           # the clock, commits, retries, stored replies, plug-ins
docker build -t gloryland .     # the whole thing, as it runs on Railway
```

The programs' tests need them built first: `cargo build-sbf --manifest-path programs/glory_feed/Cargo.toml` (and the same for `plugins/market/program`), then point `SBF_OUT_DIR` at the output.

The repo layout is the rule that keeps the engine honest. `crates/` and `programs/` are law code: a test scans them for floats, randomness, clocks and unordered maps, and another scans every Rust and TOML file in the repo for money words. Money code is allowed under `plugins/` and nowhere else.

```
crates/glory_math    fixed point, sha256
crates/glory_index   the index and the feed record (shared with the program)
crates/glory_engine  the laws, the map, replay, forks
crates/glory_run     the engine's command line (the runner calls it)
programs/glory_feed  the Solana feed
runner/              the 15-minute clock, the AI leaders, posting, the web server
web/                 the 3D world
plugins/market/      the market program, its keeper and its panel
dataprep/            Python that turns downloaded data into the tables the engine carries
```

## Built before and during dev3pack

Before 27 Nov: research, reading papers, downloading data and writing the plan. None of that is code and none of it is in this repo except as the data tables `dataprep/` produced.

During: all the code. The first commit is `06ce917` on 27 Nov ("tests first, every function a stub"). The git history has every step after that.

## What's stood in for, said plainly

This is a slice of a bigger build, cut to fit the hackathon. These parts are placeholders and the real laws come after:

- Food. Here it's land times a fixed density (19.83 people per 100 km², the NEAR model's mean for sapiens bands, Vidal-Cordasco et al. 2025) divided by headcount. The real food law, plants and climate per cell, is next.
- Skills don't move yet. That part of the index sits at its base.
- Only leaders split. The engine's own split above 3,000 people is switched off for this world.
- Five world years per update, fixed. The adaptive clock comes later. Five was measured, not guessed (`examples/slice_years.rs`): it's where EXPAND and SPLIT both land about 3.5% away from HOLD.
- The land's colours are today's Earth. Sea level is the start value (−42.88 m) and doesn't move yet. The ice, CO₂ and temperature laws are built and tested in the engine (`orbit.rs`, `glacial.rs`) but not wired into this world.
- One supplier posts the feed. More suppliers and an outside check come later.

## Sources

- Relief: NOAA NCEI ETOPO 2022, doi:10.25921/fd45-gt74
- Land colour: NASA Blue Marble, "Whole world - land and oceans 12000" (public domain, via Wikimedia Commons)
- Death rates: Gurven & Kaplan 2007, Population and Development Review
- Start sea level: Spratt & Lisiecki 2016
- Orbit: Laskar et al. 2004
- Ice, CO₂ and temperature: Talento & Ganopolski 2021
- Forager density: Vidal-Cordasco et al. 2025 (bioRxiv 10.1101/2025.09.23.678019)
- Start peoples' sites: the papers listed in each site's notes (Richter et al. 2017, Hublin et al. 2017, Grün et al. 2020, Dirks et al. 2017, and others)
- Characters: Quaternius (CC0), see `web/public/citizens/CREDITS.txt`

## Licence

The code is MIT (see `LICENSE`). The data and assets keep their own terms, listed above.
