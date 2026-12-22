#![windows_subsystem = "windows"]

use std::error::Error;
use std::fs::{self, File};
use std::path::PathBuf;

use slint::ComponentHandle;

fn main() -> Result<(), Box<dyn Error>> {
    let dir = PathBuf::from(std::env::var("APPDATA")?).join("Listecky");
    fs::create_dir_all(&dir)?;

    // Dvě spuštěné instance by si navzájem přepisovaly data.
    let lock = File::create(dir.join("listecky.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }

    listecky::create_app(dir.join("listecky.json"))?.run()?;
    Ok(())
}
