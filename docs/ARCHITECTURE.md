# Architecture

## Packages

| Package | Holds | Touches the system |
| --- | --- | --- |
| `core` | Text buffer, undo, editing commands, find, Markdown analysis, the Formatted view's rules | No |
| `files` | Open, atomic save, change detection, crash recovery | Disk |
| `mac` | What Blood's `ui` lacks: menus, alerts, Finder events, light or dark | AppKit |
| `app` | Windows, layout, input, drawing | Through the other two |

A behaviour that can be described without pixels belongs in `core`, with a test.

## Text

`core.Buffer` keeps UTF-8 text in chunks, so an edit costs about the same in a 10 MB file as in a
short one. Offsets are bytes. The caret moves by grapheme. Every change goes through
`Document.edit`, which records it for undo and joins quick typing into one step.

## Markdown

`core.analyze` parses the whole text after each edit and returns the styled spans, headings, tables
and blocks. `core/commonmark` is a port of pulldown-cmark, the parser Tern uses, and it keeps source
offsets. Both views draw from that one parse. In Formatted, `core.live_line` decides what a line
hides. The block with the caret hides nothing.

Files in `core/fixtures/markdown` hold Tern's own output, so the tests fail if the two drift apart.
`tools/oracle/fuzz.sh` does the same with random documents.

## A window

`Win` is plain data: an `Editor`, a find bar and sizes. Input changes it, then `Win.layout` lays out
the lines on screen. Text widths come from the `Measure` service. The app measures with CoreText and
the tests use a fixed-width font, so clicks, wrapping and scrolling are tested without a window.
`view.blood` only draws what layout produced.

Lines that did not change since the last frame keep their layout, because measuring is the slow part.

A line with Hebrew, Arabic or another right-to-left script goes through `bidi.blood`. It orders the line
by the Unicode rules in `ui.tokens`, plus the rule for bracket pairs that `ui` leaves out. Explicit
direction controls are ignored. Joined letters that differ only in colour are drawn whole, once per
colour, each through a clipped box. Those boxes come last, because `ui` drops what is painted after one.

## The event loop

`App.update` handles a message and never blocks. Work that needs AppKit or the disk is queued in
`App.todo` as an `Ask`, and `App.run` does it between frames. A panel can therefore run its own event
loop while no update is in progress. Input that arrives while work is waiting joins the same queue, so
keys, clicks and shortcuts in a window happen in the order the user made them.

Two threads help the window thread:

- `keep_snapshots` owns the recovery folder. It takes jobs in order, so a snapshot that arrives late
  can't bring back text that was saved or given up.
- `keep_counting` counts the words of large documents once typing pauses.

## Files

- **Save** writes a temporary file and renames it over the old one, keeping the file's metadata.
  `Stamp` records what the file looked like when it was opened. If it differs at save time, BloodMD
  asks before overwriting.
- **Recovery** writes unsaved text two seconds after an edit, and typing on doesn't postpone it. Each
  run holds a lock, so the next launch takes only snapshots of runs that ended. Snapshots go to
  `~/Library/Application Support/BloodMD/Recovery`, or to `BLOODMD_RECOVERY_DIR`.
- **Questions** never put the destructive answer under Return. The answer to Don't Save counts only
  for the version it was asked about, so an edit made meanwhile is asked about again.

## Known limits

- The whole document is parsed on every edit. That takes about 10 ms per megabyte of dense Markdown.
- An open find bar searches the document again on every edit, which takes a few milliseconds per
  megabyte.
- `ui` doesn't tell the app which text an input method wants replaced, so holding a key repeats it
  instead of offering accents.
- One line of hundreds of kilobytes is slow to type in, because the whole line is measured again.
- Scrolling such a line with find open is slow if it holds right-to-left text and thousands of matches.
- `ui` cancels a logout while BloodMD asks about unsaved documents. Log out again afterwards.
