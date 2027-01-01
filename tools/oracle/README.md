# Markdown oracle

Prints Tern's `markdown::analyze` and Formatted line plans as text. The Blood port must print the
same text for the same document.

- `core/fixtures/markdown/*.golden` is this tool's output for the `.md` beside it, so `blood test`
  needs no Rust. Regenerate with `bloodmd-oracle golden core/fixtures/markdown`.
- `./fuzz.sh [DOCS] [SECONDS] [SEED]` builds both sides, runs random documents through them and
  shrinks what differs. It stops after 45 seconds unless told otherwise.
- `./bench.sh` times both on 100 KB and 1 MB documents.
- `bloodmd-oracle tables` prints `core/commonmark/unicode_data.blood`, probed from the crates Tern
  uses.

The Blood side is `mdcheck/`, a program that prints `core.dump_markdown` of each document it gets.

Versions are pinned to Tern's lock file, because they decide the output.
