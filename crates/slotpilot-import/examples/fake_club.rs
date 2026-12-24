//! Writes the files of the made-up club into a folder, in both formats
//! there are (`Data/` and `Old/`), to try the data import out by hand and
//! for the pictures of the handbook. Every name in them is invented.
//!
//! ```sh
//! cargo run -p slotpilot-import --features fake --example fake_club -- <folder>
//! ```

use std::error::Error;
use std::fs;
use std::path::PathBuf;

use slotpilot_import::fake;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args().nth(1).ok_or("give a folder")?);
    for (name, bytes) in fake::sqlite_files()
        .into_iter()
        .chain(fake::paradox_files())
    {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap_or(&folder))?;
        fs::write(path, bytes)?;
    }
    Ok(())
}
