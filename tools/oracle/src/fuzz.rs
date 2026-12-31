//! Random documents through both implementations, and the smallest document that differs.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use crate::dump::dump;

/// Tern's own fragments (`span_diff.rs`, `shown_oracle.rs`), plus the constructs they skip.
const FRAGMENTS: &[&str] = &[
    "# Title\n",
    "## Closed ##\n",
    "#hashtag\n",
    "#5 priority\n",
    "===\n",
    "Setext\n---\n",
    "plain *em* **strong** `code` ~~del~~ text\n",
    "[link](https://x.y) and ![img](a.png)\n",
    "[the reference manual]\n",
    "[the reference manual]: https://example.com\n",
    "[the reference manual][] and ![alt][the reference manual]\n",
    "[][the reference manual] and ![][the reference manual]\n",
    "> [quoted]: /def 'title'\n",
    "Use \\*lit\\* 1\\. \\\\ AT&amp;T &copy; <https://x.y> <me@x.y> <a:b>\n",
    "Hard break\\\n",
    "Spaces break  \n",
    "> quote line\n",
    "> > nested quote\n",
    "> > second nested line\n",
    "> > > triple\n",
    "> > print(x)\n",
    "> >>> 1 + 1\n",
    "> > ```\n",
    "> <div>\n",
    "    > indented gt\n",
    ">\ttab quote\n",
    "> \t> spaced tab nested\n",
    ">\t> tab nested\n",
    ">     > code in quote\n",
    ">    > four spaces nested\n",
    "lazy continuation\n",
    "- > quoted item\n",
    "  > list quote continuation\n",
    "> - > deep\n",
    ">   > deeper\n",
    "- item\n",
    "  - nested item\n",
    "-\n",
    "*   wide item\n",
    "+     code item\n",
    "1. ordered\n",
    "2) other ordered\n",
    "- [ ] task\n",
    "- [x] done\n",
    "- [ ]\n",
    "> - [x] done\n",
    "\t- tab item\n",
    "\t- [ ] tab task\n",
    ">\t- quoted tab item\n",
    "1. > ordered\n",
    "   > r\n",
    "\t1. tab ordered\n",
    "```\n",
    "````\n",
    "~~~\n",
    "```rust\n",
    "`````  \n",
    "  ```\n",
    "    ```\n",
    "- ```\n",
    "let x = 1;\n",
    "> ```\n",
    "> ~~~\n",
    "> code\n",
    "> a `multi\n",
    "> line` b\n",
    ">\t> x `tab\n",
    "x `span\n",
    "  > x `y\n",
    "> <span\n",
    "> class=\"q\">t</span>\n",
    "> a <!-- c\n",
    "<!--\n",
    "-->\n",
    "<?php\n",
    "?>\n",
    "<!DOCTYPE x>\n",
    "<![CDATA[ x ]]>\n",
    "<pre>\n",
    "</pre>\n",
    "<a href='x' b=c d>e</a> <br/> </b >\n",
    "<b>\n",
    "    indented code\n",
    "\tindented tab code\n",
    "| a | b |\n|---|---|\n| [the reference manual] | 2 |\n",
    "| a | b |\n|:--|--:|\n| *c* `x\\|y` | 2 | 3 |\n| \\\\| [t](u) ~~z~~ |\n| 1 |\n",
    "> | q |\n> |---|\n> | 1 |\n",
    "a | b\n--|:-:\n1 | 2\n",
    "| c | &amp; <b> [^1] |\n",
    "---\n",
    "* * *\n",
    "___\n",
    "<div>html</div>\n",
    "text[^1]\n",
    "![^1] [^2]\n",
    "[^1]: note\n",
    "[^1]:\n",
    "    footnote body\n",
    "> # h\n",
    "# &copy;\t\n",
    ">\n",
    ">a\n",
    "\\# not a heading \\> \\- \\[x\\]\n",
    "AT&amp;T &copy; &#169; &#xA9; &bogus; & &amp &NotEqualTilde;\n",
    "# Caf&eacute; &lt;h&gt; &#10;x\n",
    "Read [the manual][docs] or [docs] or [docs][] or [DOCS].\n",
    "![alt][img] and ![img][] and ![img] and [*em* \\]][docs] and [][docs]\n",
    "[undefined] and [x][undefined]\n",
    "- [docs] item\n",
    "[docs]: https://example.com\n",
    "[docs]: <a b> (paren title)\n",
    "[img]: a.png \"Title\"\n",
    "[multi]:\n",
    "  /dest\n",
    "  \"title\"\n",
    "- [item-def]: /x\n",
    "[a\nb]: /u\n",
    "[\u{1e9e}]: /u\n",
    "[ss] [SS] [\u{df}]\n",
    "***a** b* **a*b***c** _x_y_ __z__ a_b_c\n",
    "*a _b* c_ ~d~ ~~~e~~~ *\u{e9}*\u{201c}x\u{201d}\n",
    "[a [b](c) d](e) ![a [b](c)](d) [x](<y z> \"t\")\n",
    "# Title with `code`, *em* and **strong**\n",
    "## [link](https://x.y) &amp; ![img](a.png) <b>html</b> <https://x.y>\n",
    "### Closing hashes ###\n",
    "#\n",
    "#### \\# escaped [^1] &copy; [the reference manual]\n",
    "- ## Heading in a list item\n",
    "Two line\nsetext title\n===\n",
    "###### Six\n",
    "####### Seven is a paragraph\n",
    "  ## Indented\n",
    "#\tTab heading\n",
    "Trailing spaces   \n---\n",
    "# Emoji \u{1f44d}\u{1f3fd} and \u{4e2d}\u{6587} ~~del~~\n",
    "It's 3.14, e.g. caf\u{e9}s \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} \u{1f1fa}\u{1f1f8}\u{1f1f8} \u{5d0}\"\u{5d1} \u{30ab}\u{30bf} x_1\n",
    "\u{2028}line\u{85}sep\u{b}x\u{c}y\rz\n",
    "\n",
    "\n",
    "\n",
    "\n",
];

const CHARS: &[&str] = &[
    ">", " ", " ", "\t", "-", "+", "`", "``", "~", "#", "=", "a", "b", "\n", "\n", "\n", "*", "*",
    "_", "**", "[", "]", "(", ")", "<", ">", "1", ".", "|", "|", "x", "\\", "\\", "&", "&",
    "amp;", "copy;", "#169;", "#x41;", "#10;", "#1;", ";", "https://e.c", "m@e.c", ":", "!",
    "\"", "'", "\r\n", "\r", "[d]", "[d]: /u", "]:", "](", "[^", "[^d]", "[^d]: ", "|-|", "\n|-|\n",
    "---", "```", "<b", "</b>", "<!--", "-->", "<?", "?>", "=\"", "/", "\u{e9}", "\u{a0}",
    "\u{201c}", "- ", "> ", "# ", "1. ", "    ", "- [ ] ", "\u{b}", "\u{c}", "\0",
];

const LINES: &[&str] = &[
    "---", "--- ", "---\t", "----", "...", "... ", "..", " ---", "---x", "title: x", "", " ",
    "\t", "# h", "Setext", "===", "- a", "```", "> q",
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

fn fragments(rng: &mut Rng, lines: &[&str]) -> String {
    let mut text: String = (0..1 + rng.below(11))
        .map(|_| match rng.below(4) {
            0 => rng.pick(lines),
            _ => rng.pick(FRAGMENTS),
        })
        .collect();
    if rng.below(5) == 0 {
        text = text.replace('\n', "\r\n");
    }
    if rng.below(7) == 0 {
        text.truncate(text.trim_end_matches(['\r', '\n']).len());
    }
    text
}

/// Whole lines, so `---` blocks land at the start and in the middle.
fn lines(rng: &mut Rng) -> String {
    let ending = if rng.below(4) == 0 { "\r\n" } else { "\n" };
    let mut text: String = (0..1 + rng.below(8))
        .map(|_| format!("{}{ending}", rng.pick(LINES)))
        .collect();
    if rng.below(7) == 0 {
        text.truncate(text.len() - ending.len());
    }
    if rng.below(8) == 0 {
        text.insert(0, '\u{feff}');
    }
    text
}

fn chars(rng: &mut Rng, most: usize) -> String {
    (0..1 + rng.below(most)).map(|_| rng.pick(CHARS)).collect()
}

/// Characters from a handful of kinds, which meet far more often than out of the whole set.
fn few_chars(rng: &mut Rng) -> String {
    let set: Vec<&str> = (0..2 + rng.below(6)).map(|_| rng.pick(CHARS)).chain(["\n"]).collect();
    (0..1 + rng.below(60)).map(|_| rng.pick(&set)).collect()
}

/// Prefix bytes around code spans and inline HTML, whose lines can align in many ways.
fn prefixes(rng: &mut Rng) -> String {
    const SET: &[&str] = &[" ", " ", "  ", "    ", "\t", ">", ">", "> ", "\n", "\n>", "\r\n", "a"];
    let open = rng.pick(&["`", "``", "<b ", "<b c='", "<!-- "]);
    let close = match open {
        "<b " => ">",
        "<b c='" => "'>",
        "<!-- " => "-->",
        ticks => ticks,
    };
    let middle: String = (0..1 + rng.below(20)).map(|_| rng.pick(SET)).collect();
    format!("{}x {open}{middle}{close} y\n", rng.pick(&["", "> ", "> > ", "- ", "- > "]))
}

/// Delimiters, labels and words made of characters from all of Unicode.
fn unicode(rng: &mut Rng) -> String {
    const MARKS: &[&str] = &["*", "**", "_", "~~", " ", "a", "1", ".", "'", "\n", "[", "]", "]: /u\n"];
    const ENDS: &[usize] = &[0x100, 0x3000, 0x3000, 0x10000, 0x20000, 0x110000];
    (0..1 + rng.below(20))
        .map(|_| {
            if rng.below(2) == 0 {
                return rng.pick(MARKS).to_string();
            }
            let end = ENDS[rng.below(ENDS.len())];
            char::from_u32(rng.below(end) as u32).map_or(String::new(), String::from)
        })
        .collect()
}

/// A fragment document with a few characters inserted or removed.
fn mutated(rng: &mut Rng, corpus: &[&str]) -> String {
    let mut text = fragments(rng, corpus);
    for _ in 0..1 + rng.below(4) {
        let mut at = rng.below(text.len() + 1);
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        if rng.below(3) == 0 {
            if at < text.len() {
                text.remove(at);
            }
        } else {
            text.insert_str(at, rng.pick(CHARS));
        }
    }
    text
}

fn document(rng: &mut Rng, i: usize, corpus: &[&str]) -> String {
    match i % 8 {
        0 => fragments(rng, corpus),
        1 => chars(rng, 24),
        2 => mutated(rng, corpus),
        3 => chars(rng, 80),
        4 => few_chars(rng),
        5 => prefixes(rng),
        6 => unicode(rng),
        _ => lines(rng),
    }
}

/// The Blood program, answering one framed document at a time.
struct Port {
    program: PathBuf,
    child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
}

impl Port {
    fn start(program: PathBuf) -> Self {
        let mut child = Command::new(&program)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the Blood program");
        let to = child.stdin.take().unwrap();
        let from = BufReader::new(child.stdout.take().unwrap());
        Self { program, child, to, from }
    }

    fn ask(&mut self, text: &str) -> Option<String> {
        write!(self.to, "{}\n{text}", text.len()).ok()?;
        self.to.flush().ok()?;
        let mut size = String::new();
        self.from.read_line(&mut size).ok()?;
        let mut reply = vec![0; size.trim().parse().ok()?];
        self.from.read_exact(&mut reply).ok()?;
        String::from_utf8(reply).ok()
    }

    /// The port's dump, or a note that it trapped.
    fn dump(&mut self, text: &str) -> String {
        self.ask(text).unwrap_or_else(|| {
            let _ = self.child.kill();
            let _ = self.child.wait();
            *self = Self::start(self.program.clone());
            "trap\n".into()
        })
    }
}

/// The first line that differs: Tern's, then the port's.
fn first_difference(want: &str, got: &str) -> Option<(String, String)> {
    if want == got {
        return None;
    }
    let (mut want, mut got) = (want.lines(), got.lines());
    loop {
        let (w, g) = (want.next(), got.next());
        if w != g {
            return Some((w.unwrap_or("(end)").into(), g.unwrap_or("(end)").into()));
        }
    }
}

/// Removes ever smaller pieces while the document still differs.
fn shrink(port: &mut Port, mut text: String) -> String {
    let mut size = text.chars().count().div_ceil(2);
    while size > 0 {
        let ends: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain([text.len()])
            .collect();
        let smaller = (0..ends.len() - 1).step_by(size.div_ceil(2)).find_map(|i| {
            let mut t = text.clone();
            t.replace_range(ends[i]..ends[(i + size).min(ends.len() - 1)], "");
            (t.len() < text.len() && dump(&t) != port.dump(&t)).then_some(t)
        });
        match smaller {
            Some(t) => {
                text = t;
                size = size.min(text.chars().count());
            }
            None => size /= 2,
        }
    }
    text
}

/// Returns whether every document matched.
pub fn run(program: PathBuf, docs: usize, limit: Duration, seed: u64, corpus: &[String]) -> bool {
    let corpus: Vec<&str> = corpus
        .iter()
        .flat_map(|t| t.split_inclusive('\n'))
        .filter(|l| l.len() < 400)
        .collect();
    let mut port = Port::start(program);
    let mut rng = Rng(seed);
    let started = Instant::now();
    let (mut ran, mut failed) = (0, 0);
    let mut examples: BTreeMap<String, (String, String)> = BTreeMap::new();
    while ran < docs && started.elapsed() < limit {
        let text = document(&mut rng, ran, &corpus);
        ran += 1;
        if dump(&text) == port.dump(&text) {
            continue;
        }
        failed += 1;
        if examples.len() < 12 && failed < 200 {
            let small = shrink(&mut port, text);
            if let Some(lines) = first_difference(&dump(&small), &port.dump(&small)) {
                examples.insert(small, lines);
            }
        }
    }
    println!(
        "{ran} documents in {:.1}s, seed {seed:#x}: {failed} mismatches",
        started.elapsed().as_secs_f64()
    );
    for (text, (want, got)) in &examples {
        println!("  {text:?}\n    tern  {want}\n    blood {got}");
    }
    let _ = port.child.kill();
    let _ = port.child.wait();
    failed == 0
}
