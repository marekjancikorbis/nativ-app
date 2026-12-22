#![windows_subsystem = "windows"]

mod store;

use std::error::Error;
use std::fs::{self, File};
use std::path::PathBuf;
use std::rc::Rc;

use slint::{Model, VecModel};

slint::include_modules!();

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(std::env::var("APPDATA")?).join("Listecky");
    fs::create_dir_all(&dir)?;

    // Dvě spuštěné instance by si navzájem přepisovaly data.
    let lock = File::create(dir.join("listecky.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }

    let path = dir.join("listecky.json");
    let notes = Rc::new(VecModel::from(store::load(&path)?));

    let app = App::new()?;
    app.set_notes(notes.clone().into());
    app.run()?;

    store::save(&path, &notes.iter().collect::<Vec<_>>())?;
    Ok(())
}
