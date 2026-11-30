mod canvas;
mod popup;
mod settings;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::{App, Popup};
use crate::theme::Theme;

pub fn draw(frame: &mut Frame, app: &App) {
    let theme = &app.theme.theme;
    let settings_height = app.rows().len() as u16 + 2;

    let [canvas_area, settings_area, message_area, keys_area] = Layout::vertical([
        Constraint::Min(6),
        Constraint::Length(settings_height),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    canvas::draw(frame, canvas_area, app);
    settings::draw(frame, settings_area, app);
    draw_message(frame, message_area, app);
    draw_keys(frame, keys_area, theme);

    match &app.popup {
        Popup::Picker(picker) => popup::draw_picker(frame, picker, theme),
        Popup::Confirm { deadline, .. } => popup::draw_confirm(frame, *deadline, theme),
        Popup::Help => popup::draw_help(frame, theme),
        Popup::None => {}
    }
}

pub fn panel<'a>(title: &'a str, theme: &Theme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .title(Span::styled(
            format!(" {title} "),
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        ))
}

fn draw_message(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let Some(message) = &app.message else {
        return;
    };

    let color = if message.error {
        theme.error
    } else {
        theme.accent
    };
    let line = Line::from(Span::styled(
        format!(" {}", message.text),
        Style::new().fg(color),
    ));
    frame.render_widget(Paragraph::new(line), area);
}

fn draw_keys(frame: &mut Frame, area: Rect, theme: &Theme) {
    let keys = [
        ("←↑↓→", "move"),
        ("tab", "screen"),
        ("j/k", "select"),
        ("h/l", "change"),
        ("enter", "pick"),
        ("w", "apply"),
        ("u", "undo"),
        ("?", "help"),
        ("q", "quit"),
    ];

    let mut spans = vec![Span::raw(" ")];
    for (key, action) in keys {
        spans.push(Span::styled(key, Style::new().fg(theme.primary)));
        spans.push(Span::styled(
            format!(" {action}  "),
            Style::new().fg(theme.muted),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

// rect of the given size in the middle of `area`, never bigger than it
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);

    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}
