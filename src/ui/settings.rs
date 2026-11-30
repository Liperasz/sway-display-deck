use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, Row};
use crate::model::format_scale;
use crate::ui::panel;

const LABEL_WIDTH: usize = 28;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let Some(output) = app.selected_output() else {
        frame.render_widget(
            Paragraph::new("No screens found").block(panel("Settings", theme)),
            area,
        );
        return;
    };

    let title = format!("{} · {}", output.title(), output.name);
    let block = panel(&title, theme);
    let config = &output.draft;
    let on_off = |value: bool| if value { "on" } else { "off" }.to_string();

    let mut lines: Vec<Line> = Vec::new();
    for (i, row) in app.rows().into_iter().enumerate() {
        let (label, value, hint) = match row {
            Row::Enabled => ("Enabled", on_off(config.enabled), String::new()),
            Row::Resolution => ("Resolution", config.mode.resolution_label(), String::new()),
            Row::Refresh => ("Refresh rate", config.mode.refresh_label(), String::new()),
            Row::Scale => {
                let (w, h) = config.logical_size();
                (
                    "Scale",
                    format_scale(config.scale),
                    format!("looks like {w}×{h}  (+/- fine)"),
                )
            }
            Row::Rotation => (
                "Rotation",
                config.transform.label().to_string(),
                String::new(),
            ),
            Row::AdaptiveSync => (
                "Adaptive sync (VRR)",
                on_off(config.adaptive_sync),
                String::new(),
            ),
            Row::Lid => (
                "Turn off when lid is closed",
                on_off(app.lid_draft),
                "only while another screen is on".to_string(),
            ),
        };

        let selected = i == app.row;
        let marker = if selected { "› " } else { "  " };
        let label_style = if selected {
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let value_text = if selected {
            format!("‹ {value} ›")
        } else {
            format!("  {value}  ")
        };

        lines.push(Line::from(vec![
            Span::styled(marker, Style::new().fg(theme.primary)),
            Span::styled(format!("{label:<LABEL_WIDTH$}"), label_style),
            Span::styled(
                value_text,
                Style::new().fg(theme.text).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  {hint}"), Style::new().fg(theme.dim)),
        ]));
    }

    frame.render_widget(Paragraph::new(lines).block(block), area);
}
