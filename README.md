# sticky

<img src="assets/icon.png" width="64" align="right">

A small sticky note app built with Rust and [Slint](https://slint.dev).

Notes fade from yellow to pale over about two weeks unless you edit them, so you can see which ones you haven't touched in a while. Notes save automatically as you type.

<img src="screenshot.png" width="300">

## Download

Get `sticky.exe` from [Releases](https://github.com/marekjancikorbis/nativ-app/releases/latest). There's nothing to install: just run it.
The exe isn't signed, so Windows SmartScreen will warn you the first time you run it. Click **More info**, then **Run anyway**.

Notes are stored in `%APPDATA%\sticky-notes.txt` on Windows, and in `~/.local/share/sticky-notes.txt` on Linux and macOS.

## Build

```
cargo build --release
```
