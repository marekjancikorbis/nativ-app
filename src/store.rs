//! Ukládání lístečků do JSON souboru v profilu uživatele.

use std::fs;
use std::io;
use std::path::Path;

use crate::Note;

/// Načte lístečky. Poškozený soubor odloží stranou, aby ho další uložení nepřepsalo.
pub fn load(path: &Path) -> io::Result<Vec<Note>> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    match serde_json::from_slice(&data) {
        Ok(notes) => Ok(notes),
        Err(_) => {
            fs::rename(path, path.with_extension("poskozeno.json"))?;
            Ok(Vec::new())
        }
    }
}

/// Zapisuje přes dočasný soubor, takže pád uprostřed zápisu nezničí stará data.
pub fn save(path: &Path, notes: &[Note]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(notes)?)?;
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("listecky-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_and_load_keeps_notes() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("listecky.json");
        assert!(load(&path).unwrap().is_empty());

        let notes = vec![Note {
            text: "Koupit mléko\na žluťoučkého koně".into(),
            x: 12.5,
            ..Default::default()
        }];
        save(&path, &notes).unwrap();
        save(&path, &notes).unwrap(); // přepsání existujícího souboru
        assert_eq!(load(&path).unwrap(), notes);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupted_file_is_kept_aside() {
        let dir = temp_dir("corrupted");
        let path = dir.join("listecky.json");
        fs::write(&path, "{ rozbité").unwrap();

        assert!(load(&path).unwrap().is_empty());
        assert!(!path.exists());
        assert!(path.with_extension("poskozeno.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
