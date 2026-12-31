//! Tern's Markdown analysis as text, for checking the Blood port. See `README.md`.

mod bench;
mod dump;
mod fuzz;
mod tables;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "usage:
  bloodmd-oracle dump FILE
  bloodmd-oracle golden DIR
  bloodmd-oracle fuzz PROGRAM CORPUS [DOCS] [SECONDS] [SEED]
  bloodmd-oracle bench FILE...
  bloodmd-oracle sample BYTES
  bloodmd-oracle tables UNICODE_SEGMENTATION_TABLES_RS";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn corpus(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|x| x == "md"))
        .collect();
    files.sort();
    files
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["dump", file] => print!("{}", dump::dump(&read(Path::new(file)))),
        ["golden", dir] => {
            for path in corpus(Path::new(dir)) {
                std::fs::write(path.with_extension("golden"), dump::dump(&read(&path))).unwrap();
            }
        }
        ["fuzz", program, dir, rest @ ..] => {
            let number = |i: usize, default: u64| {
                rest.get(i).map_or(default, |n| n.parse().expect("a number"))
            };
            let texts: Vec<String> = corpus(Path::new(dir)).iter().map(|p| read(p)).collect();
            let clean = fuzz::run(
                PathBuf::from(program),
                number(0, 200_000) as usize,
                Duration::from_secs(number(1, 45)),
                number(2, 0x1234_5678_9abc_def1).max(1),
                &texts,
            );
            if !clean {
                return ExitCode::FAILURE;
            }
        }
        ["bench", files @ ..] if !files.is_empty() => {
            for file in files {
                bench::run(file, &read(Path::new(file)));
            }
        }
        ["sample", bytes] => print!("{}", bench::sample(bytes.parse().expect("a number"))),
        ["tables", source] => print!("{}", tables::unicode_data(&read(Path::new(source)))),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
