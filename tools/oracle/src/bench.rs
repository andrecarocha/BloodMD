//! Times `markdown::analyze`, and writes the document both sides are timed on.

use std::hint::black_box;
use std::time::Instant;

use tern_core::markdown::analyze;

/// Tern's own benchmark section (`live_bench.rs`), repeated up to `bytes`.
pub fn sample(bytes: usize) -> String {
    let mut text = String::new();
    for i in 0.. {
        let section = format!(
            "## Section {i}\n\n\
             Some **bold** text with a [link](https://example.com/{i}) and `code` é ⌘.\n\
             Another line of *prose* that wraps around for a while to look real.\n\n\
             - item one\n- [ ] task {i}\n- [x] done {i}\n  1. nested ordered\n\n\
             > quoted **text** {i}\n> second quote line\n\n\
             ```rust\nfn f{i}() -> u32 {{\n    {i}\n}}\n```\n\n\
             | a | b | c |\n|---|:-:|--:|\n| {i} | **x** | y |\n| 1 | 2 | 3 |\n\n\
             ---\n\n"
        );
        if text.len() + section.len() > bytes {
            break;
        }
        text.push_str(&section);
    }
    text
}

pub fn run(name: &str, text: &str) {
    let mut samples: Vec<f64> = (0..41)
        .map(|_| {
            let started = Instant::now();
            black_box(analyze(black_box(text)));
            started.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    samples.sort_by(f64::total_cmp);
    println!(
        "{name}: {} bytes, analyze median {:.3} ms, min {:.3} ms",
        text.len(),
        samples[samples.len() / 2],
        samples[0]
    );
}
