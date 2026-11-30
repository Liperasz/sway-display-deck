use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::App;
use crate::model::format_scale;
use crate::ui::panel;

// terminal cells are about twice as tall as they are wide
const CELL_ASPECT: f64 = 2.0;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;

    let mut block = panel("Arrangement", theme);
    if app.is_dirty() {
        block = block.title_bottom(Line::from(Span::styled(
            " unapplied changes (w to apply) ",
            Style::new().fg(theme.accent),
        )));
    }
    if let Some(warning) = app.layout_warning() {
        block = block.title_bottom(
            Line::from(Span::styled(
                format!(" {warning} "),
                Style::new().fg(theme.error),
            ))
            .alignment(Alignment::Right),
        );
    }
    let inner = block.inner(area);
    frame.render_widget(block, area);

    // the last line lists the screens that are off, so they can still be selected
    let off: Vec<(usize, String)> = app
        .outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| !o.draft.enabled)
        .map(|(i, o)| (i, format!("{} ({})", o.title(), o.name)))
        .collect();
    let drawing = Rect {
        height: inner
            .height
            .saturating_sub(if off.is_empty() { 0 } else { 1 }),
        ..inner
    };

    if !off.is_empty() && inner.height > 0 {
        let mut spans = vec![Span::styled(" off: ", Style::new().fg(theme.dim))];
        for (i, label) in off {
            let style = if i == app.selected {
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.muted)
            };
            spans.push(Span::styled(label, style));
            spans.push(Span::raw("  "));
        }
        let line_area = Rect {
            y: inner.bottom() - 1,
            height: 1,
            ..inner
        };
        frame.render_widget(Paragraph::new(Line::from(spans)), line_area);
    }

    draw_screens(frame, drawing, app);
}

fn draw_screens(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let screens: Vec<(usize, crate::layout::Rect)> = app
        .outputs
        .iter()
        .enumerate()
        .filter(|(_, o)| o.draft.enabled)
        .map(|(i, o)| (i, o.draft.rect()))
        .collect();
    if screens.is_empty() || area.width < 4 || area.height < 3 {
        return;
    }

    // bounding box of the whole layout, fitted into the area keeping the proportions
    let min_x = screens.iter().map(|(_, r)| r.x).min().unwrap_or(0);
    let min_y = screens.iter().map(|(_, r)| r.y).min().unwrap_or(0);
    let max_x = screens.iter().map(|(_, r)| r.right()).max().unwrap_or(1);
    let max_y = screens.iter().map(|(_, r)| r.bottom()).max().unwrap_or(1);
    let (layout_w, layout_h) = ((max_x - min_x).max(1) as f64, (max_y - min_y).max(1) as f64);

    let factor = (area.width as f64 / layout_w).min(area.height as f64 * CELL_ASPECT / layout_h);
    let offset_x = (area.width as f64 - layout_w * factor) / 2.0;
    let offset_y = (area.height as f64 - layout_h * factor / CELL_ASPECT) / 2.0;

    // edges are rounded on their own, so screens that touch share the same column or row
    let column = |x: i32| area.x + (offset_x + (x - min_x) as f64 * factor).round() as u16;
    let line =
        |y: i32| area.y + (offset_y + (y - min_y) as f64 * factor / CELL_ASPECT).round() as u16;

    for (i, rect) in screens {
        let output = &app.outputs[i];
        let selected = i == app.selected;

        let left = column(rect.x).min(area.right().saturating_sub(1));
        let top = line(rect.y).min(area.bottom().saturating_sub(1));
        let right = column(rect.right()).clamp(left + 1, area.right());
        let bottom = line(rect.bottom()).clamp(top + 1, area.bottom());
        let cell = Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        };

        let border = if selected {
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.border)
        };
        let block = Block::bordered()
            .border_type(if selected {
                BorderType::Thick
            } else {
                BorderType::Rounded
            })
            .border_style(border);

        let config = &output.draft;
        let name_style = if selected {
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text).add_modifier(Modifier::BOLD)
        };
        let lines = vec![
            Line::from(Span::styled(output.name.clone(), name_style)),
            Line::from(Span::styled(output.title(), Style::new().fg(theme.muted))),
            Line::from(Span::styled(
                format!(
                    "{} @ {}",
                    config.mode.resolution_label(),
                    config.mode.refresh_label()
                ),
                Style::new().fg(theme.muted),
            )),
            Line::from(Span::styled(
                format!("scale {}", format_scale(config.scale)),
                Style::new().fg(theme.muted),
            )),
        ];

        // text starts in the vertical middle of the box when there is room
        let inner_height = cell.height.saturating_sub(2) as usize;
        let padding = inner_height.saturating_sub(lines.len()) / 2;
        let mut text = vec![Line::raw(""); padding];
        text.extend(lines);

        frame.render_widget(
            Paragraph::new(text)
                .alignment(Alignment::Center)
                .block(block),
            cell,
        );
    }
}
