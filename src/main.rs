// no console window behind the app on Windows
#![windows_subsystem = "windows"]
// Notes fade like paper on a sunny monitor: the longer since you last touched one, the paler it gets.
use slint::{Model, ModelRc, SharedString, VecModel};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::SystemTime};

slint::slint! {
    #[edition = "1.19"]
    export struct Note { text: string, fade: float }

    export component App inherits Window {
        title: "notes";
        icon: @image-url("../assets/icon.png");
        preferred-width: 300px;
        preferred-height: 520px;
        background: #26282b;
        default-font-size: 14px;

        in-out property <[Note]> notes;
        callback add();
        callback edited(int, string);
        callback remove(int);

        VerticalLayout {
            padding: 14px;
            spacing: 12px;

            Rectangle {
                height: 34px;
                border-radius: 2px;
                background: add-area.has-hover ? #34373b : transparent;
                border-width: 1px;
                border-color: #3d4045;
                Text { text: "+ new note"; color: #b8bcc2; }
                add-area := TouchArea { clicked => { root.add(); } }
            }

            Flickable {
                VerticalLayout {
                    alignment: start;
                    spacing: 12px;
                    for n[i] in root.notes: Rectangle {
                        // fresh canary yellow -> sun-bleached paper over ~2 weeks
                        property <color> paper: #f6d943.mix(#e4dfc9, 1 - n.fade);
                        background: paper;
                        drop-shadow-blur: 6px;
                        drop-shadow-offset-y: 2px;
                        drop-shadow-color: #0006;

                        VerticalLayout {
                            // the glue strip: the only part of a sticky note that is really sticky
                            Rectangle {
                                height: 22px;
                                background: paper.darker(0.07);
                                x-area := TouchArea {
                                    x: parent.width - 28px;
                                    width: 28px;
                                    clicked => { root.remove(i); }
                                }
                                Text {
                                    x: parent.width - 22px;
                                    text: "×";
                                    font-size: 16px;
                                    color: x-area.has-hover ? #000 : #0006;
                                }
                            }
                            HorizontalLayout {
                                padding: 12px;
                                padding-top: 8px;
                                TextInput {
                                    text: n.text;
                                    wrap: word-wrap;
                                    single-line: false;
                                    color: #2b2618;
                                    min-height: 40px;
                                    edited => { root.edited(i, self.text); }
                                }
                            }
                        }
                    }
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

// one note per line: "<unix secs>\t<text with \\ and \n escaped>"
fn encode(notes: &[(u64, String)]) -> String {
    notes
        .iter()
        .map(|(t, s)| format!("{t}\t{}\n", s.replace('\\', "\\\\").replace('\n', "\\n")))
        .collect()
}

fn decode(data: &str) -> Vec<(u64, String)> {
    data.lines()
        .filter_map(|line| {
            let (t, s) = line.split_once('\t')?;
            let mut out = String::new();
            let mut chars = s.chars();
            while let Some(c) = chars.next() {
                match (c, c == '\\') {
                    (_, true) => out.push(if chars.next() == Some('n') { '\n' } else { '\\' }),
                    (c, false) => out.push(c),
                }
            }
            Some((t.parse().ok()?, out))
        })
        .collect()
}

fn to_row((t, s): &(u64, String)) -> Note {
    let age = now().saturating_sub(*t) as f32;
    Note { text: s.into(), fade: (age / FADE_SECS).min(1.0) }
}

fn main() -> Result<(), slint::PlatformError> {
    let path = store_path();
    let data = Rc::new(RefCell::new(decode(&std::fs::read_to_string(&path).unwrap_or_default())));
    let model = Rc::new(VecModel::from(data.borrow().iter().map(to_row).collect::<Vec<_>>()));

    let save = {
        let (data, path) = (data.clone(), path.clone());
        move || {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            // write to a temp file first so a crash mid-write can't wipe the notes
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, encode(&data.borrow())).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    };

    let app = App::new()?;
    app.set_notes(ModelRc::from(model.clone()));

    app.on_add({
        let (data, model, save) = (data.clone(), model.clone(), save.clone());
        move || {
            data.borrow_mut().insert(0, (now(), String::new()));
            model.insert(0, Note { text: SharedString::new(), fade: 0.0 });
            save();
        }
    });

    app.on_edited({
        let (data, save) = (data.clone(), save.clone());
        move |i, text: SharedString| {
            if let Some(n) = data.borrow_mut().get_mut(i as usize) {
                *n = (now(), text.into());
            }
            save();
        }
    });

    app.on_remove({
        let (data, model, save) = (data.clone(), model.clone(), save.clone());
        move |i| {
            let i = i as usize;
            if i < model.row_count() {
                data.borrow_mut().remove(i);
                model.remove(i);
                save();
            }
        }
    });

    app.run()
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        let notes = vec![(1, "a\nb\\n c\t".to_string()), (2, String::new())];
        assert_eq!(super::decode(&super::encode(&notes)), notes);
    }
}
