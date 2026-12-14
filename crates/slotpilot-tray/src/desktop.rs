//! What the runtime needs of the desktop it runs on; each system has its
//! own (`desktop_linux.rs`, `desktop_native.rs`).

use crate::menu::Menu;

/// A question the user answers with one of two buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub text: String,
    pub yes: String,
    pub no: String,
}

/// Something the user should know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub text: String,
}

/// Nothing here waits for the user.
pub trait Desktop {
    /// Shows this menu behind the icon from now on.
    fn show(&mut self, menu: Menu);
    /// Asks in a dialog of the system; `answer` hears the answer once, `false`
    /// also if it cannot be asked.
    fn ask(&mut self, question: Question, answer: Box<dyn FnOnce(bool) + Send>);
    fn tell(&mut self, message: Message);
    /// Called before the tray ends: what was just told still gets out, if
    /// that takes no more than a moment.
    fn finish(&mut self) {}
    /// Opens an address in the browser.
    fn open_url(&mut self, url: String) {
        std::thread::spawn(move || {
            if let Err(error) = slotpilot_control::open::url(&url) {
                tracing::error!("cannot open {url} in the browser: {error}");
            }
        });
    }
    /// Opens a folder in the file manager.
    fn open_folder(&mut self, folder: std::path::PathBuf) {
        std::thread::spawn(move || {
            if let Err(error) = slotpilot_control::open::folder(&folder) {
                tracing::error!("cannot open {}: {error}", folder.display());
            }
        });
    }
}
