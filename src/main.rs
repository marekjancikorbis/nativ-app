// no console window behind the app on Windows
#![windows_subsystem = "windows"]
// Notes fade like paper on a sunny monitor: the longer since you last touched one, the paler it gets.
use slint::{Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::SystemTime};

slint::slint! {
    #[edition = "1.19"]
    export struct Note { text: string, fade: float, x: length, y: length, z: float }

    export component App inherits Window {
        title: "notes";
        icon: @image-url("../assets/icon.png");
        preferred-width: 900px;
        preferred-height: 600px;
        background: @radial-gradient(circle, #2d3034 0%, #1f2124 100%);
        default-font-size: 15px;

        in-out property <[Note]> notes;
        callback add(length, length);
        callback edited(int, string);
        callback remove(int);
        callback raise(int);
        callback moved(int, length, length);

        // double-click empty board = new note right there
        TouchArea {
            double-clicked => { root.add(self.mouse-x - 90px, self.mouse-y - 13px); }
        }

        if root.notes.length == 0: Text {
            text: "double-click anywhere to stick a note";
            color: #70747b;
        }

        for n[i] in root.notes: note := Rectangle {
            x: n.x;
            y: n.y;
            z: n.z;
            width: 180px;
            height: 180px;
            // fresh canary yellow -> sun-bleached paper over ~2 weeks
            property <color> paper: #f6d943.mix(#e4dfc9, 1 - n.fade);
            background: @linear-gradient(165deg, paper.brighter(0.06) 0%, paper 55%, paper.darker(0.03) 100%);
            drop-shadow-blur: drag.pressed ? 22px : 10px;
            drop-shadow-offset-y: drag.pressed ? 10px : 4px;
            drop-shadow-color: drag.pressed ? #0009 : #0007;

            // the glue strip doubles as the drag handle
            Rectangle {
                y: 0;
                height: 26px;
                background: paper.darker(0.08);
            }
            drag := TouchArea {
                y: 0;
                height: 26px;
                mouse-cursor: drag.pressed ? MouseCursor.grabbing : MouseCursor.grab;
                pointer-event(e) => {
                    if e.kind == PointerEventKind.down { root.raise(i); }
                    if e.kind == PointerEventKind.up { root.moved(i, note.x, note.y); }
                }
                moved => {
                    note.x = clamp(note.x + self.mouse-x - self.pressed-x, 0, max(0, root.width - note.width));
                    note.y = clamp(note.y + self.mouse-y - self.pressed-y, 0, max(0, root.height - note.height));
                }
            }

            x-area := TouchArea {
                x: parent.width - 28px;
                width: 28px;
                y: 0;
                height: 26px;
                clicked => { root.remove(i); }
            }
            Text {
                x: parent.width - 21px;
                y: 3px;
                text: "×";
                font-size: 16px;
                color: x-area.has-hover ? #000c : #0004;
            }

            Rectangle {
                x: 14px;
                y: 36px;
                width: parent.width - 28px;
                height: parent.height - 48px;
                clip: true;
                TextInput {
                    width: parent.width;
                    height: parent.height;
                    // a brand-new note is empty: put the cursor in it
                    init => { if n.text == "" { self.focus(); } }
                    text: n.text;
                    wrap: word-wrap;
                    single-line: false;
                    color: #2b2618;
                    edited => { root.edited(i, self.text); }
                }
            }
        }

        // + button for people who don't double-click
        add-btn := TouchArea {
            x: root.width - 64px;
            y: root.height - 64px;
            width: 44px;
            height: 44px;
            z: 1000000;
            clicked => { root.add(40px + mod(root.notes.length, 8) * 28px, 40px + mod(root.notes.length, 8) * 28px); }
            Rectangle {
                border-radius: 22px;
                background: add-btn.has-hover ? #f6d943 : #3a3d42;
                Text {
                    text: "+";
                    font-size: 24px;
                    color: add-btn.has-hover ? #2b2618 : #c9ccd1;
                }
            }
        }
    }
}

const FADE_SECS: f32 = 14.0 * 86400.0;

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs()
}

fn store_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| ".".into());
    base.join("sticky-notes.txt")
}

struct Saved {
    t: u64,
    x: f32,
    y: f32,
    text: String,
}

// one note per line, back-to-front: "<unix secs>\t<x>\t<y>\t<text with \\ and \n escaped>"
fn encode(notes: &[Saved]) -> String {
    notes
        .iter()
        .map(|n| {
            let text = n.text.replace('\\', "\\\\").replace('\n', "\\n");
            format!("{}\t{}\t{}\t{text}\n", n.t, n.x, n.y)
        })
        .collect()
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(if chars.next() == Some('n') { '\n' } else { '\\' }),
            c => out.push(c),
        }
    }
    out
}

fn decode(data: &str) -> Vec<Saved> {
    data.lines()
        .enumerate()
        .filter_map(|(k, line)| {
            let p: Vec<&str> = line.splitn(4, '\t').collect();
            let t = p[0].parse().ok()?;
            match p[..] {
                [_, x, y, text] if x.parse::<f32>().is_ok() && y.parse::<f32>().is_ok() => Some(Saved {
                    t,
                    x: x.parse().unwrap(),
                    y: y.parse().unwrap(),
                    text: unescape(text),
                }),
                // 0.1.0 files had no position: fan old notes out diagonally
                _ => Some(Saved {
                    t,
                    x: 40.0 + (k % 8) as f32 * 28.0,
                    y: 40.0 + (k % 8) as f32 * 28.0,
                    text: unescape(line.split_once('\t')?.1),
                }),
            }
        })
        .collect()
}

fn fade(t: u64) -> f32 {
    (now().saturating_sub(t) as f32 / FADE_SECS).min(1.0)
}

fn main() -> Result<(), slint::PlatformError> {
    let path = store_path();
    let saved = decode(&std::fs::read_to_string(&path).unwrap_or_default());
    // model holds what's on screen; times holds each note's last-edit time, same order
    let times = Rc::new(RefCell::new(saved.iter().map(|n| n.t).collect::<Vec<_>>()));
    let model = Rc::new(VecModel::from(
        saved
            .iter()
            .enumerate()
            .map(|(k, n)| Note { text: n.text.as_str().into(), fade: fade(n.t), x: n.x, y: n.y, z: k as f32 })
            .collect::<Vec<_>>(),
    ));

    let save = {
        let (model, times, path) = (model.clone(), times.clone(), path.clone());
        move || {
            let mut rows: Vec<(Note, u64)> = model.iter().zip(times.borrow().iter().copied()).collect();
            rows.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
            let out: Vec<Saved> =
                rows.into_iter().map(|(n, t)| Saved { t, x: n.x, y: n.y, text: n.text.into() }).collect();
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // write to a temp file first so a crash mid-write can't wipe the notes
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, encode(&out)).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    };
    let top_z = {
        let model = model.clone();
        move || model.iter().map(|n| n.z).fold(0.0, f32::max) + 1.0
    };

    let app = App::new()?;
    app.set_notes(ModelRc::from(model.clone()));

    app.on_add({
        let (model, times, save, top_z) = (model.clone(), times.clone(), save.clone(), top_z.clone());
        move |x, y| {
            times.borrow_mut().push(now());
            model.push(Note { text: SharedString::new(), fade: 0.0, x: x.max(0.0), y: y.max(0.0), z: top_z() });
            save();
        }
    });

    app.on_edited({
        let (model, times, save) = (model.clone(), times.clone(), save.clone());
        move |i, text| {
            let i = i as usize;
            if let Some(mut n) = model.row_data(i) {
                times.borrow_mut()[i] = now();
                n.text = text;
                n.fade = 0.0;
                model.set_row_data(i, n);
                save();
            }
        }
    });

    app.on_raise({
        let model = model.clone();
        move |i| {
            if let Some(mut n) = model.row_data(i as usize) {
                n.z = top_z();
                model.set_row_data(i as usize, n);
            }
        }
    });

    app.on_moved({
        let (model, save) = (model.clone(), save.clone());
        move |i, x, y| {
            if let Some(mut n) = model.row_data(i as usize) {
                (n.x, n.y) = (x, y);
                model.set_row_data(i as usize, n);
                save();
            }
        }
    });

    app.on_remove({
        let (model, times, save) = (model.clone(), times.clone(), save.clone());
        move |i| {
            let i = i as usize;
            if i < model.row_count() {
                times.borrow_mut().remove(i);
                model.remove(i);
                save();
            }
        }
    });

    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let notes = vec![
            Saved { t: 1, x: 10.5, y: 20.0, text: "a\nb\\n c\t".into() },
            Saved { t: 2, x: 0.0, y: 0.0, text: String::new() },
        ];
        let back = decode(&encode(&notes));
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].t, back[0].x, back[0].y, back[0].text.as_str()), (1, 10.5, 20.0, "a\nb\\n c\t"));
        assert_eq!(back[1].text, "");
    }

    #[test]
    fn reads_old_format() {
        let back = decode("5\tbuy milk\\nnow\n");
        assert_eq!((back[0].t, back[0].text.as_str()), (5, "buy milk\nnow"));
    }
}
