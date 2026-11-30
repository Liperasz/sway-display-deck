use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::Alignment;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, List, ListItem, ListState, Paragraph};

use crate::app::Picker;
use crate::theme::Theme;
use crate::ui::{centered, panel};

pub fn draw_picker(frame: &mut Frame, picker: &Picker, theme: &Theme) {
    let width = picker
        .items
        .iter()
        .map(|i| i.chars().count())
        .max()
        .unwrap_or(10)
        .max(picker.title.len() + 2) as u16
        + 6;
    let height = picker.items.len() as u16 + 2;
    let area = centered(frame.area(), width, height);

    let items: Vec<ListItem> = picker
        .items
        .iter()
        .map(|item| ListItem::new(item.as_str()))
        .collect();
    let list = List::new(items)
        .block(panel(&picker.title, theme).style(Style::new().bg(theme.popup)))
        .style(Style::new().fg(theme.text))
        .highlight_style(
            Style::new()
                .fg(theme.on_primary)
                .bg(theme.primary)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("› ");
    let mut state = ListState::default().with_selected(Some(picker.selected));

    frame.render_widget(Clear, area);
    frame.render_stateful_widget(list, area, &mut state);
}

pub fn draw_confirm(frame: &mut Frame, deadline: Instant, theme: &Theme) {
    let left = deadline.saturating_duration_since(Instant::now()).as_secs() + 1;
    let area = centered(frame.area(), 44, 6);

    let key = |text: &'static str| {
        Span::styled(
            text,
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        )
    };
    let lines = vec![
        Line::from(Span::styled(
            "Keep these display settings?",
            Style::new().fg(theme.text).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("Reverting in {left} s"),
            Style::new().fg(theme.accent),
        )),
        Line::raw(""),
        Line::from(vec![
            key("enter"),
            Span::styled(" keep    ", Style::new().fg(theme.muted)),
            key("esc"),
            Span::styled(" revert", Style::new().fg(theme.muted)),
        ]),
    ];

    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .block(panel("Confirm", theme).style(Style::new().bg(theme.popup))),
        area,
    );
}

pub fn draw_help(frame: &mut Frame, theme: &Theme) {
    let keys = [
        ("tab  shift+tab  [ ]", "select the next / previous screen"),
        ("← ↑ ↓ →", "put the screen on that side of the others"),
        ("a", "cycle alignment (top, middle, bottom)"),
        ("j  k", "move between settings"),
        ("h  l", "previous / next value"),
        ("enter", "open the list of values (or toggle)"),
        ("space", "toggle on / off"),
        ("+  -", "fine scale in steps of 0.05"),
        ("w  ctrl+s", "apply (asks to keep, reverts in 15 s)"),
        ("u", "discard unapplied changes"),
        ("q  esc", "quit"),
    ];

    let lines: Vec<Line> = keys
        .iter()
        .map(|(key, action)| {
            Line::from(vec![
                Span::styled(format!(" {key:<20}"), Style::new().fg(theme.primary)),
                Span::styled(*action, Style::new().fg(theme.text)),
            ])
        })
        .collect();
    let area = centered(frame.area(), 66, lines.len() as u16 + 2);

    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(panel("Keys", theme).style(Style::new().bg(theme.popup))),
        area,
    );
}
