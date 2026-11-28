//! `glory_run <command> <dir> ...`: see the library docs. JSON on stdout; an error goes to stderr with exit 1.
//!
//!   glory_run init <dir>
//!   glory_run step <dir> <years> <choices>     choices: "0=EXPAND,1=HOLD,2=SPLIT,..." (every living people)
//!   glory_run preview <dir> <years>
//!   glory_run state <dir>
//!   glory_run verify <dir>

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let years = |s: &str| {
        s.parse::<u32>()
            .map_err(|_| glory_run::RunError(format!("bad years {s:?}")))
    };
    let out = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["init", d] => glory_run::init(Path::new(d)),
        ["step", d, y, c] => years(y).and_then(|y| glory_run::step(Path::new(d), y, c)),
        ["preview", d, y] => years(y).and_then(|y| glory_run::preview(Path::new(d), y)),
        ["state", d] => glory_run::state(Path::new(d)),
        ["verify", d] => glory_run::verify(Path::new(d)),
        _ => Err(glory_run::RunError(
            "usage: glory_run init|step|preview|state|verify <dir> ...".into(),
        )),
    };
    match out {
        Ok(json) => println!("{json}"),
        Err(e) => {
            eprintln!("glory_run: {}", e.0);
            std::process::exit(1);
        }
    }
}
