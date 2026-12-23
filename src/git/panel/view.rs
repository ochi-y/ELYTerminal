use std::path::Path;

use ely_gpui_component::{
    feedback::Alert,
    git::{ChangeSection, Changed, ChangesList, CommitInput, CommitList, DiffViewer},
    i18n::text,
    lists::GitStatus,
    overlays::{ConfirmDialog, Dialog},
    primitives::{Icon, IconName, Severity},
    theme::{ActiveTheme, TextSize},
    typography::{Caption, Ellipsis},
};
use gpui::{
    App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use super::{GitPanel, State};
use crate::git::{Change, Repo};

/// The most files a section lists: Ely's list draws every row, and each row costs every frame.
const LISTED: usize = 500;

/// `path` as the panel shows it, one string to a path, on one line: as it is, or quoted as git quotes a name with control characters, quotes, backslashes or bytes not in UTF-8.
pub(super) fn shown(path: &Path) -> SharedString {
    // Git ends a folder with a slash, and no file shares a folder's name.
    let bytes = path.as_os_str().as_encoded_bytes();
    let bytes = bytes.strip_suffix(b"/").unwrap_or(bytes);
    let plain = |c: char| !c.is_control() && c != '"' && c != '\\';
    if let Ok(text) = std::str::from_utf8(bytes)
        && text.chars().all(plain)
    {
        return text.to_string().into();
    }
    let mut out = String::from("\"");
    let octal = |out: &mut String, byte: u8| out.push_str(&format!("\\{byte:03o}"));
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '"' | '\\' => out.extend(['\\', c]),
                c if c.is_control() => {
                    let mut bytes = [0; 4];
                    for byte in c.encode_utf8(&mut bytes).bytes() {
                        octal(&mut out, byte);
                    }
                }
                c => out.push(c),
            }
        }
        for &byte in chunk.invalid() {
            octal(&mut out, byte);
        }
    }
    out.push('"');
    out.into()
}

pub(super) fn is_folder(path: &Path) -> bool {
    path.as_os_str().as_encoded_bytes().ends_with(b"/")
}

/// Changes as the rows of Ely's list.
fn rows(changes: &[Change]) -> Vec<Changed> {
    let row = |change: &Change| Changed {
        path: shown(&change.path),
        status: change.status,
        lines: None,
    };
    changes.iter().take(LISTED).map(row).collect()
}

/// Listed and total changes, when the list leaves some out.
fn cut(repo: &Repo) -> Option<(usize, usize)> {
    let sections = [
        &repo.conflicted,
        &repo.staged,
        &repo.unstaged,
        &repo.untracked,
    ];
    let total: usize = sections.iter().map(|changes| changes.len()).sum();
    let listed: usize = sections
        .iter()
        .map(|changes| changes.len().min(LISTED))
        .sum();
    (listed < total).then_some((listed, total))
}

/// The key of what discarding `change` costs.
fn loss(change: &Change, section: ChangeSection) -> &'static str {
    match (section, change.status) {
        (ChangeSection::Untracked, _) if is_folder(&change.path) => "et.git.loss_folder",
        (ChangeSection::Untracked, _) | (_, GitStatus::Added | GitStatus::Renamed) => {
            "et.git.loss_file"
        }
        _ => "et.git.loss_changes",
    }
}

/// HEAD's name: its branch, or its commit's short id while detached.
fn head(repo: &Repo) -> (IconName, String) {
    match (&repo.branch, &repo.commit) {
        (Some(branch), _) => (IconName::GitBranch, branch.clone()),
        (None, Some(commit)) => (
            IconName::GitCommitHorizontal,
            commit.chars().take(7).collect(),
        ),
        (None, None) => (IconName::GitCommitHorizontal, "HEAD".into()),
    }
}

/// Ely's key for what a diff from `section` shows.
fn compared(section: ChangeSection) -> &'static str {
    match section {
        ChangeSection::Conflicted => "git.changes.conflicted",
        ChangeSection::Staged => "git.changes.staged",
        ChangeSection::Unstaged => "git.changes.unstaged",
        ChangeSection::Untracked => "git.changes.untracked",
        ChangeSection::Ignored => "git.changes.ignored",
    }
}

/// A small heading, as the changes list draws its own.
fn heading(words: SharedString, cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .px_2()
        .py_1()
        .text_size(theme.text_size(TextSize::Xs))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.colors.fg_muted)
        .child(words)
}

impl GitPanel {
    /// The open diff over the window, below the title bar.
    fn diff_dialog(&self, cx: &Context<Self>) -> Option<Dialog> {
        let diff = self.diff.as_ref()?;
        let path = shown(&diff.change.path);
        let (close, pick) = (cx.entity(), cx.entity());
        let title = text(cx, compared(diff.section), &[]);
        let dialog = Dialog::new("git-diff", title, move |_, cx| {
            close.update(cx, |panel, cx| {
                log::debug!("git panel: the diff closes");
                panel.diff = None;
                cx.notify();
            })
        })
        .fullscreen();
        Some(match &diff.lines {
            Ok(lines) => dialog.child(
                DiffViewer::from_stretches("git-diff-lines", path, lines.clone())
                    .layout(self.layout)
                    .on_layout(move |layout, _, cx| {
                        pick.update(cx, |panel, cx| {
                            log::debug!("git panel: the diff lays out {layout:?}");
                            panel.layout = layout;
                            cx.notify();
                        })
                    }),
            ),
            Err(note) => dialog
                .child(div().font_weight(FontWeight::MEDIUM).child(path))
                .child(Caption::new(text(cx, note, &[]))),
        })
    }

    /// The question before a discard, which cannot be taken back.
    fn discard_dialog(&self, cx: &Context<Self>) -> Option<ConfirmDialog> {
        let (change, section) = self.discarding.clone()?;
        let (close, confirm) = (cx.entity(), cx.entity());
        let title = text(
            cx,
            "et.git.discard_title",
            &[("path", &shown(&change.path))],
        );
        let cost = text(cx, loss(&change, section), &[]);
        let dialog = ConfirmDialog::new("git-discard", title, cost, {
            move |_, cx| {
                close.update(cx, |panel, cx| {
                    panel.discarding = None;
                    cx.notify();
                })
            }
        });
        let confirmed = move |_: &mut Window, cx: &mut App| {
            let change = change.clone();
            confirm.update(cx, |panel, cx| panel.discard(change, section, cx))
        };
        Some(
            dialog
                .confirm(text(cx, "et.git.discard", &[]))
                .destructive()
                .on_confirm(confirmed),
        )
    }
}

impl Render for GitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div().size_full().flex().flex_col().gap_2();
        let (repo, commits) = match &self.state {
            State::Reading => return root,
            State::Outside => {
                return root.child(Caption::new(text(cx, "et.git.outside", &[])).px_2());
            }
            State::Failed(error) => {
                let failed = text(cx, "et.git.status_failed", &[]);
                let failed = Alert::new("git-failed", Severity::Danger, failed);
                return root.child(failed.body(error.clone()));
            }
            State::Read(repo, commits) => (repo, commits.clone()),
        };
        let theme = cx.theme();
        let (icon, name) = head(repo);
        let branch = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .text_size(theme.text_size(TextSize::Sm))
            .font_weight(FontWeight::MEDIUM)
            .child(Icon::new(icon).color(theme.colors.fg_muted))
            .child(div().min_w_0().child(Ellipsis::new(name.clone())));
        let error = self.error.as_ref().map(|(what, said)| {
            let dismiss = cx.entity();
            Alert::new("git-error", Severity::Danger, text(cx, what, &[]))
                .body(said.clone())
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |panel, cx| {
                        panel.error = None;
                        cx.notify();
                    })
                })
        });
        let (act, all, flip, commit) = (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let selected = (self.diff.as_ref()).map(|diff| (diff.section, shown(&diff.change.path)));
        let changes = ChangesList::new("git-changes", rows(&repo.staged), rows(&repo.unstaged))
            .conflicted(rows(&repo.conflicted))
            .untracked(rows(&repo.untracked))
            .when_some(selected, |list, (section, path)| {
                list.selected(section, path)
            })
            .on_action(move |row, section, action, _, cx| {
                act.update(cx, |panel, cx| panel.row_action(row, section, action, cx))
            })
            .on_all(move |stage, _, cx| all.update(cx, |panel, cx| panel.all(stage, cx)));
        let staged = repo.staged.len();
        let message = CommitInput::new("git-commit", &self.subject, &self.body, name, staged)
            .amend(self.amend)
            .on_amend(move |on, _, cx| {
                flip.update(cx, |panel, cx| {
                    log::debug!("git panel: amend {on}");
                    panel.amend = on;
                    cx.notify();
                })
            })
            .on_commit(move |_, cx| commit.update(cx, |panel, cx| panel.commit(cx)));
        let recent = (!commits.is_empty()).then(|| {
            let list = CommitList::new("git-commits", commits);
            div().flex_1().min_h_0().child(list)
        });
        root.child(branch)
            .children(error)
            .child(
                div()
                    .id("git-changes-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(cut(repo).map(|(listed, total)| {
                        let (listed, total) = (listed.to_string(), total.to_string());
                        let counts = [("listed", listed.as_str()), ("total", total.as_str())];
                        Caption::new(text(cx, "et.git.listed", &counts)).px_2()
                    }))
                    .child(changes),
            )
            .child(message)
            .children(
                recent
                    .is_some()
                    .then(|| heading(text(cx, "et.git.commits", &[]), cx)),
            )
            .children(recent)
            .children(self.diff_dialog(cx))
            .children(self.discard_dialog(cx))
    }
}
