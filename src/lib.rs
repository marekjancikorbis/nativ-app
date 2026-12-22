mod store;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{Model, VecModel};

slint::include_modules!();

/// Uloží aktuální stav a případnou chybu ukáže v horní liště.
fn save(app: &App, path: &Path) {
    let notes: Vec<Note> = app.get_notes().iter().collect();
    let error = match store::save(path, &notes) {
        Ok(()) => String::new(),
        Err(e) => format!("Změny se nepodařilo uložit: {e}"),
    };
    app.set_error(error.into());
}

/// Vytvoří okno nad lístečky uloženými v souboru `path`.
pub fn create_app(path: PathBuf) -> Result<App, Box<dyn Error>> {
    let notes = Rc::new(VecModel::from(store::load(&path)?));

    let app = App::new()?;
    app.set_top_z(notes.iter().map(|n| n.z).max().unwrap_or(0));
    app.set_notes(notes.clone().into());

    app.on_notes_changed({
        let app = app.as_weak();
        // shortcut: ukládá se při každém úhozu, u tisíců lístečků přidat prodlevu
        move || save(&app.unwrap(), &path)
    });

    app.on_add_note({
        let app = app.as_weak();
        move |x, y| {
            let app = app.unwrap();
            let z = app.get_top_z() + 1;
            app.set_top_z(z);
            notes.push(Note {
                x,
                y,
                z,
                color: notes.row_count() as i32 % 5,
                ..Default::default()
            });
            app.invoke_notes_changed();
        }
    });

    Ok(app)
}
