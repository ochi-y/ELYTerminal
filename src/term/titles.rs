/// The titles alacritty saves before it drops the oldest.
const SAVED: usize = 4096;

/// vte keeps 16 parameters of an OSC, its number among them.
const PARTS: usize = 15;

/// The longest OSC 0 or 2 body the tap keeps; a longer one drops, logged.
pub(super) const LONGEST: usize = 65536;

/// The title a session shows, read in the output's order as vte and alacritty read it.
#[derive(Default)]
pub(crate) struct Titles {
    /// Empty while the program names none.
    title: String,
    saved: Vec<String>,
}

impl Titles {
    /// Sets the title from an OSC 0 or 2 body past its number, as vte splits it and alacritty joins it.
    pub fn set(&mut self, rest: &[u8]) -> String {
        let parts: Vec<&str> = rest
            .split(|&byte| byte == b';')
            .take(PARTS)
            .filter_map(|part| std::str::from_utf8(part).ok())
            .collect();
        self.title = parts.join(";").trim().to_owned();
        self.title.clone()
    }

    /// Saves the title: CSI 22 t.
    pub fn push(&mut self) {
        if self.saved.len() == SAVED {
            self.saved.remove(0);
        }
        self.saved.push(self.title.clone());
    }

    /// Brings the last title saved back: CSI 23 t; none when none was saved.
    pub fn pop(&mut self) -> Option<String> {
        let title = self.saved.pop()?;
        self.title.clone_from(&title);
        Some(title)
    }

    /// A full reset empties the title and those saved.
    pub fn reset(&mut self) {
        self.title.clear();
        self.saved.clear();
    }
}
