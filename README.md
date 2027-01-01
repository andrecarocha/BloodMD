# BloodMD

**A native Markdown editor for macOS, written in [Blood](https://github.com/anomalyco/blood).**

BloodMD is a port of [Tern](https://github.com/andrecarocha/tern), which is written in Rust. It aims
for the same features and the same look. It draws on the GPU through Blood's `ui` library, with no
web view.

> **Status: early development.** Keep backups of files you care about.

## Features

- **Source or Formatted.** ⌘/ switches between the raw text, styled as you type, and a live preview
  that hides markup and draws tables, bullets and checkboxes. The preview stays editable: the block
  you're in shows its Markdown.
- **Editing.** Lists, tasks and quotes continue on Enter, and Tab indents list items.
- **Outline.** The sidebar lists the headings and marks the one you're in.
- **Find.** ⌘F searches the document, ignoring case, and highlights every match.
- **Safe files.** Saves are atomic. BloodMD asks before it drops unsaved text or overwrites a file
  another app changed. After a crash it reopens unsaved text.
- **Light and dark** follow the system.

Replace, image previews, syntax highlighting, tabs and themes are not in BloodMD yet, nor in Tern.

## Build

You need macOS 15 or later, [Blood](https://github.com/anomalyco/blood) 0.0.28 and the Xcode Command Line Tools.

```sh
script/bundle-mac                        # builds and signs build/BloodMD.app
open build/BloodMD.app
open -a "$PWD/build/BloodMD.app" README.md
```

## Test

```sh
blood check
blood test
blood lint
```

`tools/oracle` compares the Markdown analysis with Tern's on random documents. It needs Rust.

## Shortcuts

| Action | Shortcut |
| --- | --- |
| New / Open / Save / Save As | ⌘N / ⌘O / ⌘S / ⇧⌘S |
| Bold / Italic / Code / Strikethrough / Link | ⌘B / ⌘I / ⌘E / ⇧⌘X / ⌘K |
| Heading 1 / 2 / 3 / Paragraph | ⌘1 / ⌘2 / ⌘3 / ⌘0 |
| Find / Next / Previous | ⌘F / ⌘G / ⇧⌘G |
| Indent / Outdent | Tab / ⇧Tab |
| Source or Formatted / Outline | ⌘/ / ⌘\\ |
| Undo / Redo | ⌘Z / ⇧⌘Z |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the code fits together.

## License

[Apache 2.0](LICENSE). Code and data from other projects keep their own licenses, named in the files
that hold them.
