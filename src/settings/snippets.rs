//! Snippets: named lines a button types with Enter.

use serde::{Deserialize, Serialize};

/// A named line, typed with Enter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Snippet {
    pub name: String,
    /// One line, holding no control character.
    pub text: String,
}

/// Each snippet named once, its text without controls.
pub fn check(snippets: &[Snippet]) -> anyhow::Result<()> {
    for (at, snippet) in snippets.iter().enumerate() {
        let name = &snippet.name;
        anyhow::ensure!(!name.trim().is_empty(), "a snippet has no name");
        anyhow::ensure!(
            !snippet.text.chars().any(char::is_control),
            "snippet {name} holds a control character"
        );
        anyhow::ensure!(
            !snippets[..at].iter().any(|other| &other.name == name),
            "snippets holds {name} twice"
        );
    }
    Ok(())
}
