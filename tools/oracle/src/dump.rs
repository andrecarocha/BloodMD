//! The text format both implementations print.

use std::fmt::Write;
use std::ops::Range;

use tern_core::Buffer;
use tern_core::live::{DisplayLine, LineKind, Live, TableRow};
use tern_core::markdown::{Style, analyze, front_matter, heading_at, stats};
use tern_core::table::{Align, Cell};

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                write!(out, "\\x{:02x}", c as u32).unwrap()
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn flags(s: &Style) -> String {
    let mut names = Vec::new();
    if s.heading > 0 {
        names.push(format!("h{}", s.heading));
    }
    for (on, name) in [
        (s.strong, "strong"),
        (s.emphasis, "emphasis"),
        (s.strikethrough, "strikethrough"),
        (s.code, "code"),
        (s.code_block, "code_block"),
        (s.link, "link"),
        (s.url, "url"),
        (s.quote, "quote"),
        (s.syntax, "syntax"),
        (s.list_marker, "list_marker"),
        (s.html, "html"),
        (s.meta, "meta"),
    ] {
        if on {
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        "plain".into()
    } else {
        names.join(",")
    }
}

fn span(r: &Range<usize>) -> String {
    format!("{}..{}", r.start, r.end)
}

fn cells(out: &mut String, label: &str, row: &[Cell]) {
    for (i, cell) in row.iter().enumerate() {
        write!(
            out,
            "  cell {label} {i} {} {}",
            span(&cell.range),
            quoted(&cell.content.text)
        )
        .unwrap();
        for run in &cell.content.runs {
            write!(out, " {}:{}", run.len, flags(&run.style)).unwrap();
        }
        out.push('\n');
    }
}

pub fn dump(text: &str) -> String {
    let mut out = String::new();
    let o = &mut out;
    let (spans, structure) = analyze(text);
    if let Some(front) = front_matter(text) {
        writeln!(o, "front {}", span(&front)).unwrap();
    }
    let words = stats(text);
    writeln!(o, "words {} minutes {}", words.words, words.reading_minutes()).unwrap();
    for s in &spans {
        writeln!(o, "span {} {}", span(&s.range), flags(&s.style)).unwrap();
    }
    for b in &structure.blocks {
        writeln!(o, "block {}", span(b)).unwrap();
    }
    for at in &structure.rules {
        writeln!(o, "rule {at}").unwrap();
    }
    for at in &structure.collapsed {
        writeln!(o, "collapsed {at}").unwrap();
    }
    for h in &structure.headings {
        writeln!(o, "heading {} {} {}", h.level, h.offset, quoted(&h.title)).unwrap();
    }
    for e in &structure.entities {
        writeln!(o, "entity {} {}", span(&e.range), quoted(&e.text)).unwrap();
    }
    for t in &structure.tables {
        write!(o, "table {}", span(&t.range)).unwrap();
        for a in &t.align {
            o.push_str(match a {
                Align::None => " none",
                Align::Left => " left",
                Align::Center => " center",
                Align::Right => " right",
            });
        }
        o.push('\n');
        cells(o, "head", &t.head);
        for (i, row) in t.rows.iter().enumerate() {
            cells(o, &i.to_string(), row);
        }
    }

    let buffer = Buffer::from(text);
    let live = Live::new(&buffer, &spans, &structure);
    let none = usize::MAX..usize::MAX;
    for ix in 0..buffer.line_count() {
        let start = buffer.line_range(ix).start;
        let plan = live.line(ix, &none);
        let kind = match plan.as_ref().map(|p| p.kind) {
            None => "source".to_string(),
            Some(LineKind::Text) => "text".into(),
            Some(LineKind::Collapsed) => "collapsed".into(),
            Some(LineKind::Rule) => "rule".into(),
            Some(LineKind::TableRow { table, row }) => match row {
                TableRow::Head => format!("table {table} head"),
                TableRow::Delimiter => format!("table {table} delimiter"),
                TableRow::Body(r) => format!("table {table} row {r}"),
            },
        };
        write!(o, "line {ix} {} {kind}", span(&buffer.line_range(ix))).unwrap();
        write!(o, " active {}", span(&live.active_lines(ix..=ix))).unwrap();
        if ix > 0 {
            let before = buffer.line_range(ix - 1).start;
            write!(o, " selected {}", span(&live.active_for_selection(before..start))).unwrap();
        }
        if let Some(h) = heading_at(&structure.headings, start) {
            write!(o, " heading {h}").unwrap();
        }
        o.push('\n');
        let Some(plan) = plan else { continue };
        for r in &plan.replace {
            writeln!(o, "  replace {} {}", span(&r.range), quoted(&r.with)).unwrap();
        }
        if let Some(task) = &plan.task {
            writeln!(o, "  task {}", span(&task.range)).unwrap();
        }
        if plan.replace.is_empty() {
            continue;
        }
        let line = buffer.line(ix);
        let shown = DisplayLine::new(&line, &plan.replace);
        writeln!(o, "  shown {}", quoted(&shown.text)).unwrap();
        o.push_str("  to_display");
        for at in 0..=line.len() {
            write!(o, " {}", shown.to_display(at)).unwrap();
        }
        o.push_str("\n  to_buffer");
        for at in 0..=shown.text.len() {
            write!(o, " {}", shown.to_buffer(at)).unwrap();
        }
        o.push('\n');
    }
    out
}
