use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::Result;
use crate::layout::{self, Align, Rect, Side};
use crate::model::{
    Mode, Output, OutputConfig, SCALE_PRESETS, SCALE_STEP, Transform, format_scale, round_scale,
};
use crate::persist::{self, Saved};
use crate::sway::{self, Sway};
use crate::theme::ThemeWatcher;
use crate::ui;

const TICK: Duration = Duration::from_millis(250);
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(15);
const MESSAGE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Enabled,
    Resolution,
    Refresh,
    Scale,
    Rotation,
    AdaptiveSync,
    Lid,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PickValue {
    Mode(Mode),
    Scale(f64),
    Transform(Transform),
}

pub struct Picker {
    pub title: String,
    pub items: Vec<String>,
    pub values: Vec<PickValue>,
    pub selected: usize,
}

pub enum Popup {
    None,
    Picker(Picker),
    // settings already applied, waiting for the user to keep them before the timeout
    Confirm {
        deadline: Instant,
        previous: Vec<(String, OutputConfig)>,
        previous_lid: bool,
    },
    Help,
}

pub struct Message {
    pub text: String,
    pub error: bool,
    shown: Instant,
}

pub struct App {
    sway: Sway,
    saved: Saved,
    events: Receiver<()>,
    pub outputs: Vec<Output>,
    pub selected: usize,
    pub row: usize,
    // lid option as saved / as being edited (same idea as current / draft)
    pub lid: bool,
    pub lid_draft: bool,
    pub popup: Popup,
    pub message: Option<Message>,
    pub theme: ThemeWatcher,
    quit_armed: bool,
    should_quit: bool,
}

impl App {
    pub fn new() -> Result<App> {
        let mut sway = Sway::connect()?;

        // a broken saved file should not block the app, it is rewritten on the next save
        let (saved, load_error) = match Saved::load() {
            Ok(saved) => (saved, None),
            Err(e) => (
                Saved::default(),
                Some(format!("Ignoring saved settings: {e}")),
            ),
        };

        let mut outputs = sway.outputs(&saved)?;
        outputs.sort_by_key(|o| (!o.current.enabled, o.current.x, o.current.y));

        let (tx, events) = mpsc::channel();
        let watch_error = sway::watch_outputs(tx).err();

        let mut app = App {
            sway,
            lid: saved.lid_disables_internal,
            lid_draft: saved.lid_disables_internal,
            saved,
            events,
            outputs,
            selected: 0,
            row: 0,
            popup: Popup::None,
            message: None,
            theme: ThemeWatcher::new(),
            quit_armed: false,
            should_quit: false,
        };
        if let Some(e) = load_error {
            app.error(e);
        } else if let Some(e) = watch_error {
            app.error(format!("Hotplug updates are off: {e}"));
        }

        Ok(app)
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        while !self.should_quit {
            terminal.draw(|frame| ui::draw(frame, self))?;

            if event::poll(TICK)?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                self.handle_key(key);
            }

            // several events arrive for one change, a single refresh is enough
            if self.events.try_iter().count() > 0 {
                self.refresh();
            }
            self.tick();
        }

        Ok(())
    }

    fn tick(&mut self) {
        if let Popup::Confirm { deadline, .. } = &self.popup
            && Instant::now() >= *deadline
        {
            self.revert();
        }

        if self
            .message
            .as_ref()
            .is_some_and(|m| m.shown.elapsed() >= MESSAGE_TIMEOUT)
        {
            self.message = None;
        }

        self.theme.reload();
    }

    // reads sway again, keeping unapplied edits of screens that are still connected
    fn refresh(&mut self) {
        let fresh = match self.sway.outputs(&self.saved) {
            Ok(fresh) => fresh,
            Err(e) => {
                self.error(format!("Cannot read outputs: {e}"));
                return;
            }
        };

        let mut outputs: Vec<Output> = Vec::new();
        for old in &self.outputs {
            if let Some(new) = fresh.iter().find(|n| n.name == old.name) {
                let mut new = new.clone();
                if old.is_dirty() && old.identifier() == new.identifier() {
                    new.draft = old.draft.clone();
                }
                new.adaptive_sync_supported &= old.adaptive_sync_supported;
                outputs.push(new);
            }
        }

        // screens plugged in since the last read go at the end of the list
        for new in fresh {
            if !outputs.iter().any(|o| o.name == new.name) {
                outputs.push(new);
            }
        }

        self.outputs = outputs;
        self.selected = self.selected.min(self.outputs.len().saturating_sub(1));
        self.row = self.row.min(self.rows().len().saturating_sub(1));
    }

    pub fn selected_output(&self) -> Option<&Output> {
        self.outputs.get(self.selected)
    }

    pub fn rows(&self) -> Vec<Row> {
        let Some(output) = self.selected_output() else {
            return Vec::new();
        };

        let mut rows = vec![Row::Enabled];
        if output.draft.enabled {
            rows.extend([Row::Resolution, Row::Refresh, Row::Scale, Row::Rotation]);
            if output.adaptive_sync_supported {
                rows.push(Row::AdaptiveSync);
            }
        }
        if output.is_internal() {
            rows.push(Row::Lid);
        }

        rows
    }

    pub fn is_dirty(&self) -> bool {
        self.lid != self.lid_draft || self.outputs.iter().any(Output::is_dirty)
    }

    pub fn info(&mut self, text: impl Into<String>) {
        self.message = Some(Message {
            text: text.into(),
            error: false,
            shown: Instant::now(),
        });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.message = Some(Message {
            text: text.into(),
            error: true,
            shown: Instant::now(),
        });
    }

    // drafts of the enabled screens as rects, plus the index of each one in self.outputs
    fn enabled_rects(&self) -> (Vec<Rect>, Vec<usize>) {
        self.outputs
            .iter()
            .enumerate()
            .filter(|(_, o)| o.draft.enabled)
            .map(|(i, o)| (o.draft.rect(), i))
            .unzip()
    }

    fn write_back(&mut self, rects: &[Rect], indices: &[usize]) {
        for (rect, &i) in rects.iter().zip(indices) {
            self.outputs[i].draft.x = rect.x;
            self.outputs[i].draft.y = rect.y;
        }
    }

    pub fn layout_warning(&self) -> Option<&'static str> {
        let (rects, _) = self.enabled_rects();
        if layout::has_overlap(&rects) {
            Some("screens overlap")
        } else if layout::has_gap(&rects) {
            Some("screens do not touch, the cursor cannot cross")
        } else {
            None
        }
    }

    // changes the selected draft and keeps the arrangement consistent with its new size
    fn edit(&mut self, change: impl FnOnce(&mut OutputConfig)) {
        let i = self.selected;
        let before = self.outputs[i].draft.clone();
        change(&mut self.outputs[i].draft);
        let after = self.outputs[i].draft.clone();
        self.quit_armed = false;

        if before.enabled != after.enabled {
            let (mut rects, indices) = self.enabled_rects();
            // a screen coming back keeps its old spot unless it now collides with another one
            if after.enabled && (layout::has_overlap(&rects) || layout::has_gap(&rects)) {
                let position = indices.iter().position(|&j| j == i).unwrap_or(0);
                layout::place(&mut rects, position, Side::Right, Align::Start);
            }
            layout::normalize(&mut rects);
            self.write_back(&rects, &indices);
            self.row = self.row.min(self.rows().len().saturating_sub(1));
            return;
        }

        if after.enabled && after.logical_size() != before.logical_size() {
            let (mut rects, indices) = self.enabled_rects();
            let Some(position) = indices.iter().position(|&j| j == i) else {
                return;
            };
            let (w, h) = after.logical_size();
            rects[position] = before.rect();
            layout::resize(&mut rects, position, w, h);
            self.write_back(&rects, &indices);
        }
    }

    fn move_selected(&mut self, side: Side) {
        let i = self.selected;
        if !self.outputs.get(i).is_some_and(|o| o.draft.enabled) {
            return;
        }

        let (mut rects, indices) = self.enabled_rects();
        if rects.len() < 2 {
            self.info("Only one screen is on, nothing to arrange");
            return;
        }
        let position = indices.iter().position(|&j| j == i).unwrap_or(0);
        let align = layout::relation(&rects, position).map_or(Align::Start, |(_, a)| a);

        layout::place(&mut rects, position, side, align);
        self.write_back(&rects, &indices);
        self.quit_armed = false;
    }

    fn cycle_align(&mut self) {
        let i = self.selected;
        let (mut rects, indices) = self.enabled_rects();
        let Some(position) = indices.iter().position(|&j| j == i) else {
            return;
        };
        let Some((side, align)) = layout::relation(&rects, position) else {
            return;
        };

        let next = align.next();
        layout::place(&mut rects, position, side, next);
        self.write_back(&rects, &indices);
        self.info(format!("Aligned to the {}", next.label(side)));
    }

    // h/l on a row: previous or next value
    fn step(&mut self, delta: i32) {
        let Some(row) = self.rows().get(self.row).copied() else {
            return;
        };
        let output = self.outputs[self.selected].clone();
        let mode = output.draft.mode;

        match row {
            Row::Enabled => self.toggle(row),
            Row::Resolution => {
                let resolutions = output.resolutions();
                let index = resolutions.iter().position(|r| r.same_resolution(&mode));
                if let Some(next) = shift(index, delta, resolutions.len()) {
                    let new = output.mode_for_resolution(&resolutions[next], mode.refresh);
                    self.edit(|c| c.mode = new);
                }
            }
            Row::Refresh => {
                let refreshes = output.refreshes(&mode);
                let index = refreshes.iter().position(|m| *m == mode);
                if let Some(next) = shift(index, delta, refreshes.len()) {
                    let new = refreshes[next];
                    self.edit(|c| c.mode = new);
                }
            }
            Row::Scale => {
                let current = output.draft.scale;
                let preset = if delta > 0 {
                    SCALE_PRESETS.iter().find(|s| **s > current + 1e-9)
                } else {
                    SCALE_PRESETS.iter().rev().find(|s| **s < current - 1e-9)
                };
                if let Some(&scale) = preset {
                    self.edit(|c| c.scale = scale);
                }
            }
            Row::Rotation => {
                let all = Transform::ALL;
                let index = all
                    .iter()
                    .position(|t| *t == output.draft.transform)
                    .unwrap_or(0);
                let next = (index as i32 + delta).rem_euclid(all.len() as i32) as usize;
                self.edit(|c| c.transform = all[next]);
            }
            Row::AdaptiveSync | Row::Lid => self.toggle(row),
        }
    }

    fn toggle(&mut self, row: Row) {
        match row {
            Row::Enabled => {
                let others_on = self
                    .outputs
                    .iter()
                    .enumerate()
                    .any(|(j, o)| j != self.selected && o.draft.enabled);
                if self.outputs[self.selected].draft.enabled && !others_on {
                    self.error("At least one screen has to stay on");
                    return;
                }
                self.edit(|c| c.enabled = !c.enabled);
            }
            Row::AdaptiveSync => self.edit(|c| c.adaptive_sync = !c.adaptive_sync),
            Row::Lid => {
                self.lid_draft = !self.lid_draft;
                self.quit_armed = false;
            }
            _ => {}
        }
    }

    fn fine_scale(&mut self, delta: f64) {
        if !self.selected_output().is_some_and(|o| o.draft.enabled) {
            return;
        }
        self.edit(|c| c.scale = round_scale(c.scale + delta));
    }

    fn open_picker(&mut self) {
        let Some(row) = self.rows().get(self.row).copied() else {
            return;
        };
        let output = self.outputs[self.selected].clone();
        let draft = &output.draft;

        let (title, values): (&str, Vec<PickValue>) = match row {
            Row::Resolution => (
                "Resolution",
                output
                    .resolutions()
                    .into_iter()
                    .map(PickValue::Mode)
                    .collect(),
            ),
            Row::Refresh => (
                "Refresh rate",
                output
                    .refreshes(&draft.mode)
                    .into_iter()
                    .map(PickValue::Mode)
                    .collect(),
            ),
            Row::Scale => {
                let mut scales = SCALE_PRESETS.to_vec();
                if !scales.iter().any(|s| (s - draft.scale).abs() < 1e-9) {
                    scales.push(draft.scale);
                    scales.sort_by(f64::total_cmp);
                }
                ("Scale", scales.into_iter().map(PickValue::Scale).collect())
            }
            Row::Rotation => (
                "Rotation",
                Transform::ALL
                    .into_iter()
                    .map(PickValue::Transform)
                    .collect(),
            ),
            _ => {
                self.toggle(row);
                return;
            }
        };

        let items = values.iter().map(|v| pick_label(v, row, draft)).collect();
        let selected = values
            .iter()
            .position(|v| match v {
                PickValue::Mode(m) if row == Row::Resolution => m.same_resolution(&draft.mode),
                PickValue::Mode(m) => *m == draft.mode,
                PickValue::Scale(s) => (s - draft.scale).abs() < 1e-9,
                PickValue::Transform(t) => *t == draft.transform,
            })
            .unwrap_or(0);

        self.popup = Popup::Picker(Picker {
            title: title.to_string(),
            items,
            values,
            selected,
        });
    }

    fn pick(&mut self, value: PickValue) {
        let output = self.outputs[self.selected].clone();
        let is_resolution = self.rows().get(self.row) == Some(&Row::Resolution);

        match value {
            PickValue::Mode(mode) if is_resolution => {
                let new = output.mode_for_resolution(&mode, output.draft.mode.refresh);
                self.edit(|c| c.mode = new);
            }
            PickValue::Mode(mode) => self.edit(|c| c.mode = mode),
            PickValue::Scale(scale) => self.edit(|c| c.scale = scale),
            PickValue::Transform(transform) => self.edit(|c| c.transform = transform),
        }
    }

    // sends the drafts to sway, then asks to keep them (anything else reverts)
    fn apply(&mut self) {
        if !self.is_dirty() {
            self.info("Nothing to apply");
            return;
        }
        if !self.outputs.iter().any(|o| o.draft.enabled) {
            self.error("At least one screen has to stay on");
            return;
        }

        let previous: Vec<(String, OutputConfig)> = self
            .outputs
            .iter()
            .map(|o| (o.name.clone(), o.current.clone()))
            .collect();
        let previous_lid = self.lid;

        // screens being turned on go first, so there is never a moment with nothing on
        let mut order: Vec<usize> = (0..self.outputs.len())
            .filter(|&i| self.outputs[i].is_dirty())
            .collect();
        order.sort_by_key(|&i| !self.outputs[i].draft.enabled);

        let mut errors: Vec<String> = Vec::new();
        for i in order {
            let output = &self.outputs[i];
            let with_adaptive_sync = output.adaptive_sync_supported
                && output.draft.adaptive_sync != output.current.adaptive_sync;
            let command = output.draft.command(&output.name, with_adaptive_sync);

            if let Err(e) = self.sway.run(&command) {
                // most often vrr on a screen without it; the option is hidden from now on
                if with_adaptive_sync && e.to_string().to_lowercase().contains("adaptive") {
                    self.outputs[i].adaptive_sync_supported = false;
                }
                errors.push(format!("{}: {e}", self.outputs[i].name));
            }
        }

        if self.lid_draft != self.lid {
            // unbindswitch fails when nothing was bound, which is fine
            let result = self.sway.run(&persist::lid_commands(self.lid_draft));
            if self.lid_draft
                && let Err(e) = result
            {
                errors.push(format!("lid: {e}"));
            }
        }

        self.refresh();
        for output in &mut self.outputs {
            output.draft = output.current.clone();
        }

        self.popup = Popup::Confirm {
            deadline: Instant::now() + CONFIRM_TIMEOUT,
            previous,
            previous_lid,
        };
        if !errors.is_empty() {
            self.error(format!("Sway refused part of it: {}", errors.join("; ")));
        }
    }

    fn keep(&mut self) {
        self.popup = Popup::None;
        self.lid = self.lid_draft;
        self.saved.update(&self.outputs, self.lid);

        match self.saved.save() {
            Ok(()) => self.info(format!("Saved to {}", persist::sway_file().display())),
            Err(e) => self.error(format!("Applied, but saving failed: {e}")),
        }
    }

    fn revert(&mut self) {
        let Popup::Confirm {
            previous,
            previous_lid,
            ..
        } = std::mem::replace(&mut self.popup, Popup::None)
        else {
            return;
        };

        let mut configs: Vec<(String, OutputConfig, bool)> = Vec::new();
        for (name, config) in previous {
            if let Some(output) = self.outputs.iter().find(|o| o.name == name)
                && output.current != config
            {
                let with_adaptive_sync = output.adaptive_sync_supported
                    && output.current.adaptive_sync != config.adaptive_sync;
                configs.push((name, config, with_adaptive_sync));
            }
        }
        configs.sort_by_key(|(_, config, _)| !config.enabled);

        let mut errors: Vec<String> = Vec::new();
        for (name, config, with_adaptive_sync) in configs {
            if let Err(e) = self.sway.run(&config.command(&name, with_adaptive_sync)) {
                errors.push(format!("{name}: {e}"));
            }
        }
        if previous_lid != self.lid_draft {
            let _ = self.sway.run(&persist::lid_commands(previous_lid));
        }
        self.lid_draft = previous_lid;

        self.refresh();
        for output in &mut self.outputs {
            output.draft = output.current.clone();
        }

        if errors.is_empty() {
            self.info("Reverted to the previous settings");
        } else {
            self.error(format!("Revert failed: {}", errors.join("; ")));
        }
    }

    fn undo(&mut self) {
        for output in &mut self.outputs {
            output.draft = output.current.clone();
        }
        self.lid_draft = self.lid;
        self.row = self.row.min(self.rows().len().saturating_sub(1));
        self.info("Unapplied changes discarded");
    }

    fn quit(&mut self) {
        if self.is_dirty() && !self.quit_armed {
            self.quit_armed = true;
            self.error("There are unapplied changes, press q again to quit");
            return;
        }
        self.should_quit = true;
    }

    fn select_output(&mut self, delta: i32) {
        if self.outputs.is_empty() {
            return;
        }
        let count = self.outputs.len() as i32;
        self.selected = (self.selected as i32 + delta).rem_euclid(count) as usize;
        self.row = self.row.min(self.rows().len().saturating_sub(1));
    }

    fn handle_key(&mut self, key: KeyEvent) {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // ctrl+c always leaves, undoing an unconfirmed apply first
        if ctrl && key.code == KeyCode::Char('c') {
            if matches!(self.popup, Popup::Confirm { .. }) {
                self.revert();
            }
            self.should_quit = true;
            return;
        }

        match &mut self.popup {
            Popup::Confirm { .. } => match key.code {
                KeyCode::Enter | KeyCode::Char('y') => self.keep(),
                KeyCode::Esc | KeyCode::Char('n') | KeyCode::Char('q') => self.revert(),
                _ => {}
            },
            Popup::Help => self.popup = Popup::None,
            Popup::Picker(picker) => match key.code {
                KeyCode::Down | KeyCode::Char('j') => {
                    picker.selected = (picker.selected + 1).min(picker.items.len() - 1);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    picker.selected = picker.selected.saturating_sub(1);
                }
                KeyCode::Home | KeyCode::Char('g') => picker.selected = 0,
                KeyCode::End | KeyCode::Char('G') => picker.selected = picker.items.len() - 1,
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let value = picker.values[picker.selected];
                    self.popup = Popup::None;
                    self.pick(value);
                }
                KeyCode::Esc | KeyCode::Char('q') => self.popup = Popup::None,
                _ => {}
            },
            Popup::None => self.handle_normal_key(key, ctrl),
        }
    }

    fn handle_normal_key(&mut self, key: KeyEvent, ctrl: bool) {
        let rows = self.rows().len();

        match key.code {
            KeyCode::Char('s') if ctrl => self.apply(),
            KeyCode::Char('w') => self.apply(),
            KeyCode::Tab | KeyCode::Char(']') => self.select_output(1),
            KeyCode::BackTab | KeyCode::Char('[') => self.select_output(-1),
            KeyCode::Left => self.move_selected(Side::Left),
            KeyCode::Right => self.move_selected(Side::Right),
            KeyCode::Up => self.move_selected(Side::Above),
            KeyCode::Down => self.move_selected(Side::Below),
            KeyCode::Char('a') => self.cycle_align(),
            KeyCode::Char('j') => self.row = (self.row + 1).min(rows.saturating_sub(1)),
            KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Char('h') => self.step(-1),
            KeyCode::Char('l') => self.step(1),
            KeyCode::Char('+') | KeyCode::Char('=') => self.fine_scale(SCALE_STEP),
            KeyCode::Char('-') => self.fine_scale(-SCALE_STEP),
            KeyCode::Enter => self.open_picker(),
            KeyCode::Char(' ') => {
                if let Some(row) = self.rows().get(self.row).copied() {
                    self.toggle(row);
                }
            }
            KeyCode::Char('u') => self.undo(),
            KeyCode::Char('?') => self.popup = Popup::Help,
            KeyCode::Char('q') | KeyCode::Esc => self.quit(),
            _ => {}
        }
    }
}

// moves an index by delta inside 0..len, None when it would leave the list or nothing changes
fn shift(index: Option<usize>, delta: i32, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }

    let index = index.unwrap_or(0) as i32;
    let next = (index + delta).clamp(0, len as i32 - 1);
    (next != index).then_some(next as usize)
}

pub fn pick_label(value: &PickValue, row: Row, draft: &OutputConfig) -> String {
    match value {
        PickValue::Mode(mode) if row == Row::Resolution => mode.resolution_label(),
        PickValue::Mode(mode) => mode.refresh_label(),
        PickValue::Scale(scale) => {
            let mut config = draft.clone();
            config.scale = *scale;
            let (w, h) = config.logical_size();
            format!("{:<5} looks like {w}×{h}", format_scale(*scale))
        }
        PickValue::Transform(transform) => transform.label().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_stays_inside_the_list() {
        assert_eq!(shift(Some(0), -1, 3), None);
        assert_eq!(shift(Some(0), 1, 3), Some(1));
        assert_eq!(shift(Some(2), 1, 3), None);
        assert_eq!(shift(None, 1, 0), None);
    }
}
