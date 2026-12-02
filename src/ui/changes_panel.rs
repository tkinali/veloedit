//! "Show Git Changes": a popup that lists what changed since the last commit, as a tree that
//! folds like VS Code's source control view (see [`crate::git::changes`] for the list itself).

use std::{collections::HashSet, path::PathBuf};

use iced::{
    Alignment, Background, Border, Element, Font, Length, border,
    font::Weight,
    widget::{
        Column, button, column, container, mouse_area, opaque, rich_text, row, scrollable, space, span, text, text::Wrapping,
    },
};

use super::{
    file_badge,
    theme::{self, C},
    virtual_list,
};
use crate::{
    git::changes::{self, Fold, Kind, Repo, Row},
    message::Message,
};

pub const SCROLL_ID: &str = "veloedit-changes-scroll";
pub const ROW_H: f32 = 26.0;
/// Highest the list grows before it scrolls.
const MAX_LIST_H: f32 = 560.0;
/// Viewport height assumed until the first scroll event reports the real one.
const DEFAULT_VIEWPORT_H: f32 = MAX_LIST_H;
const INDENT: f32 = 14.0;

/// What the popup shows and remembers while it is open.
pub struct Panel {
    /// The folders asked about (one, or the repositories below a folder).
    pub dirs: Vec<PathBuf>,
    /// `None` until git has answered. A refresh keeps showing the old list until the new one lands.
    pub repos: Option<Vec<Repo>>,
    pub folded: HashSet<Fold>,
    /// Which asking the answer must belong to (older answers are dropped).
    pub seq: u64,
    pub scroll_y: f32,
    pub scroll_h: f32,
    /// The highlighted line (an index among the visible lines): moved with the arrow keys.
    pub selected: usize,
}

impl Panel {
    pub fn new(dirs: Vec<PathBuf>, seq: u64) -> Self {
        Self { dirs, repos: None, folded: HashSet::new(), seq, scroll_y: 0.0, scroll_h: DEFAULT_VIEWPORT_H, selected: 0 }
    }

    /// Keeps the highlighted line inside the list (it got shorter).
    pub fn clamp(&mut self) {
        let last = self.rows().len().saturating_sub(1);
        self.selected = self.selected.min(last);
    }

    /// Moves the highlight by `delta` lines, not past either end.
    pub fn move_by(&mut self, delta: isize) {
        let last = self.rows().len().saturating_sub(1) as isize;
        self.selected = (self.selected as isize + delta).clamp(0, last) as usize;
    }

    /// Where the list has to scroll to show the highlighted line, when it does not show it now.
    pub fn reveal(&self) -> Option<f32> {
        let (top, bottom) = (self.selected as f32 * ROW_H, (self.selected + 1) as f32 * ROW_H);
        if top < self.scroll_y {
            Some(top)
        } else if bottom > self.scroll_y + self.scroll_h {
            Some(bottom - self.scroll_h)
        } else {
            None
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        changes::rows(self.repos.as_deref().unwrap_or(&[]), &self.folded)
    }

    /// How many changed files there are in all.
    pub fn total(&self) -> usize {
        self.repos.iter().flatten().map(|r| r.count()).sum()
    }
}

/// The color of a changed name and its letter: the same as in the sidebar and the gutter.
pub fn kind_color(c: C, kind: Kind) -> iced::Color {
    match kind {
        Kind::Modified => c.dirty,
        Kind::Untracked | Kind::Added => c.hex_ascii,
        Kind::Deleted | Kind::Conflict => c.danger,
    }
}

pub fn view<'a>(c: C, p: &'a Panel) -> Element<'a, Message> {
    let bold = Font { weight: Weight::Bold, ..Font::DEFAULT };
    let scope = match p.repos.as_deref() {
        Some([one]) => one.name.clone(),
        Some(many) if many.len() > 1 => format!("{} of {} repositories", many.iter().filter(|r| r.count() > 0).count(), many.len()),
        _ => p.dirs.first().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
    };
    let total = p.total();
    let head = row![
        text("Changes").size(14).font(bold).color(c.text_bright),
        container(text(total.to_string()).size(11).color(c.text_bright))
            .padding([1, 7])
            .style(move |_| container::Style {
                background: Some(Background::Color(c.selected)),
                border: Border { radius: border::Radius::from(9), ..Border::default() },
                ..container::Style::default()
            }),
        text(scope).size(12).color(c.dim).wrapping(Wrapping::None),
        space::horizontal(),
        small_button(c, "Collapse", Message::ChangesFoldAll(true)),
        small_button(c, "Expand", Message::ChangesFoldAll(false)),
        small_button(c, "Refresh", Message::ChangesRefresh),
        button(text("\u{00D7}").size(16).color(c.dim)).padding([0, 8]).style(theme::flat(c, false)).on_press(Message::CloseChanges),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let rows = p.rows();
    let body: Element<'a, Message> = match (&p.repos, rows.is_empty()) {
        (None, _) => note(c, "Asking git..."),
        (Some(repos), true) if repos.is_empty() => note(c, "Git did not answer: not a repository, or too slow"),
        (Some(_), true) => note(c, "No changes: everything is committed"),
        (Some(_), false) => list(c, p, &rows),
    };

    let card = container(column![head, space().height(4.0), body].spacing(6))
        .padding(12)
        .width(Length::Fill)
        .max_width(640)
        .style(move |_| container::Style {
            background: Some(Background::Color(c.sidebar)),
            border: Border { color: c.border, width: 1.0, radius: border::Radius::from(8) },
            text_color: Some(c.text),
            ..container::Style::default()
        });

    // Transparent click-away layer; the card itself swallows clicks.
    mouse_area(
        container(opaque(card))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .padding(iced::Padding { top: 56.0, bottom: 40.0, left: 24.0, right: 24.0 }),
    )
    .on_press(Message::CloseChanges)
    .into()
}

fn small_button<'a>(c: C, label: &'static str, msg: Message) -> Element<'a, Message> {
    button(text(label).size(12)).padding([4, 8]).style(theme::flat(c, false)).on_press(msg).into()
}

fn note<'a>(c: C, s: &'static str) -> Element<'a, Message> {
    container(text(s).size(12).color(c.dim)).padding([10, 4]).into()
}

fn list<'a>(c: C, p: &'a Panel, rows: &[Row]) -> Element<'a, Message> {
    let w = virtual_list::window(rows.len(), ROW_H, p.scroll_y, p.scroll_h, 6);
    let mut col = Column::new().push(space().height(w.top));
    for (i, r) in rows.iter().enumerate().take(w.end).skip(w.start) {
        col = col.push(line(c, r, i, i == p.selected));
    }
    col = col.push(space().height(w.bottom));
    // The list is as high as its rows, up to a limit; past it, it scrolls.
    let height = (rows.len() as f32 * ROW_H).min(MAX_LIST_H);
    scrollable(container(col.width(Length::Fill)).padding(iced::Padding { right: 12.0, ..iced::Padding::ZERO }))
        .id(SCROLL_ID)
        .height(height)
        .on_scroll(|v| Message::ChangesScrolled { y: v.absolute_offset().y, height: v.bounds().height })
        .into()
}

/// A file's name in its color; a deleted file's is dim and struck through.
fn file_name<'a>(c: C, name: &str, deleted: bool, color: iced::Color) -> Element<'a, Message> {
    if deleted {
        let struck: iced::widget::text::Span<'a, (), Font> = span(name.to_owned()).strikethrough(true).color(c.dim);
        rich_text([struck]).size(theme::FONT_SIZE).wrapping(Wrapping::None).into()
    } else {
        text(name.to_owned()).size(theme::FONT_SIZE).color(color).wrapping(Wrapping::None).into()
    }
}

fn arrow(c: C, open: bool) -> Element<'static, Message> {
    text(if open { "\u{25BE}" } else { "\u{25B8}" }).size(10).width(12).color(c.dim).into()
}

fn line<'a>(c: C, r: &Row, index: usize, selected: bool) -> Element<'a, Message> {
    let bold = Font { weight: Weight::Bold, ..Font::DEFAULT };
    let flat = |content: Element<'a, Message>, clickable: bool| -> Element<'a, Message> {
        let b = button(content)
            .width(Length::Fill)
            .height(ROW_H)
            .clip(true)
            .padding([0, 6])
            .style(theme::flat(c, selected));
        if clickable { b.on_press(Message::ChangesClick(index)).into() } else { b.into() }
    };
    let pad = |depth: usize| space().width(depth as f32 * INDENT);
    match r {
        Row::Repo { name, count, open, .. } => flat(
            row![arrow(c, *open), text(name.clone()).size(theme::FONT_SIZE).font(bold).color(c.text_bright), space::horizontal(), text(count.to_string()).size(11).color(c.dim)]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            true,
        ),
        Row::Group { label, count, open, .. } => flat(
            row![arrow(c, *open), text(*label).size(12).font(bold).color(c.text_bright), space::horizontal(), text(count.to_string()).size(11).color(c.dim)]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
            true,
        ),
        Row::Dir { depth, label, tint, open, .. } => {
            let color = kind_color(c, *tint);
            flat(
                row![
                    pad(*depth),
                    arrow(c, *open),
                    container(text(label.clone()).size(theme::FONT_SIZE).color(color).wrapping(Wrapping::None)).width(Length::Fill).clip(true),
                    text("\u{25CF}").size(8).font(bold).color(color),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                true,
            )
        }
        Row::File { depth, name, kind, .. } => {
            let color = kind_color(c, *kind);
            let (tag, tag_color) = file_badge::badge(name, c.is_light());
            let deleted = *kind == Kind::Deleted;
            flat(
                row![
                    pad(*depth),
                    space().width(12.0),
                    container(text(tag).size(9).font(bold).color(tag_color)).width(28).align_x(Alignment::End),
                    container(file_name(c, name, deleted, color)).width(Length::Fill).clip(true),
                    text(kind.letter()).size(10).font(bold).color(color),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
                true,
            )
        }
        Row::More(n) => container(text(format!("{n} more changes are not listed")).size(12).color(c.dim)).padding([6, 10]).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::changes::Item;

    fn panel(files: usize) -> Panel {
        let items = (0..files).map(|i| Item { path: PathBuf::from(format!("/r/f{i:03}.txt")), kind: Kind::Modified }).collect();
        let mut p = Panel::new(vec![PathBuf::from("/r")], 1);
        p.repos = Some(vec![Repo { dir: PathBuf::from("/r"), name: "r".into(), unstaged: items, ..Repo::default() }]);
        p
    }

    #[test]
    fn the_highlight_moves_by_lines_and_stays_inside_the_list() {
        let mut p = panel(5);
        p.move_by(-1);
        assert_eq!(p.selected, 0, "not above the first line");
        p.move_by(3);
        assert_eq!(p.selected, 3);
        p.move_by(12);
        assert_eq!(p.selected, 4, "not below the last line");
        p.folded = HashSet::new();
        p.repos = Some(vec![]);
        p.clamp();
        assert_eq!(p.selected, 0, "an empty list leaves it on 0");
    }

    #[test]
    fn the_list_scrolls_just_enough_to_show_the_highlighted_line() {
        let mut p = panel(100);
        p.scroll_h = 10.0 * ROW_H;
        assert_eq!(p.reveal(), None, "line 0 is in view");
        p.selected = 9;
        assert_eq!(p.reveal(), None, "the last visible line");
        p.selected = 10;
        assert_eq!(p.reveal(), Some(ROW_H), "one line further down: scroll by one line");
        p.scroll_y = 50.0 * ROW_H;
        p.selected = 40;
        assert_eq!(p.reveal(), Some(40.0 * ROW_H), "above the view: the line goes to the top");
        p.selected = 55;
        assert_eq!(p.reveal(), None, "line 55 is among the ten that show (50 to 59)");
        p.selected = 65;
        assert_eq!(p.reveal(), Some(56.0 * ROW_H), "below the view: the line goes to the bottom");
    }
}
