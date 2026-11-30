use serde::{Deserialize, Serialize};

use crate::layout::Rect;

// scale presets offered by the picker (multiples of 1/120, what wayland fractional scaling uses)
pub const SCALE_PRESETS: [f64; 8] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0];
pub const SCALE_STEP: f64 = 0.05;
pub const SCALE_MIN: f64 = 0.5;
pub const SCALE_MAX: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mode {
    pub width: i32,
    pub height: i32,
    // refresh rate in mHz, the unit sway reports
    pub refresh: i32,
}

impl Mode {
    pub fn resolution_label(&self) -> String {
        format!("{}×{}", self.width, self.height)
    }

    pub fn refresh_label(&self) -> String {
        format!("{:.2} Hz", self.refresh as f64 / 1000.0)
    }

    // three decimals so sway picks exactly this mode (60.052 and 60.000 are different modes)
    pub fn sway_arg(&self) -> String {
        format!(
            "{}x{}@{:.3}Hz",
            self.width,
            self.height,
            self.refresh as f64 / 1000.0
        )
    }

    pub fn same_resolution(&self, other: &Mode) -> bool {
        self.width == other.width && self.height == other.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Transform {
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    Flipped90,
    Flipped180,
    Flipped270,
}

impl Transform {
    pub const ALL: [Transform; 8] = [
        Transform::Normal,
        Transform::Rotate90,
        Transform::Rotate180,
        Transform::Rotate270,
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ];

    pub fn as_sway(self) -> &'static str {
        match self {
            Transform::Normal => "normal",
            Transform::Rotate90 => "90",
            Transform::Rotate180 => "180",
            Transform::Rotate270 => "270",
            Transform::Flipped => "flipped",
            Transform::Flipped90 => "flipped-90",
            Transform::Flipped180 => "flipped-180",
            Transform::Flipped270 => "flipped-270",
        }
    }

    // unknown strings fall back to normal instead of failing the whole output list
    pub fn from_sway(value: &str) -> Transform {
        Transform::ALL
            .into_iter()
            .find(|t| t.as_sway() == value)
            .unwrap_or(Transform::Normal)
    }

    pub fn label(self) -> &'static str {
        match self {
            Transform::Normal => "Normal",
            Transform::Rotate90 => "90°",
            Transform::Rotate180 => "180°",
            Transform::Rotate270 => "270°",
            Transform::Flipped => "Flipped",
            Transform::Flipped90 => "Flipped 90°",
            Transform::Flipped180 => "Flipped 180°",
            Transform::Flipped270 => "Flipped 270°",
        }
    }

    pub fn is_sideways(self) -> bool {
        matches!(
            self,
            Transform::Rotate90
                | Transform::Rotate270
                | Transform::Flipped90
                | Transform::Flipped270
        )
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputConfig {
    pub enabled: bool,
    pub mode: Mode,
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: Transform,
    pub adaptive_sync: bool,
}

impl OutputConfig {
    // size in layout coordinates, truncated the same way wlroots does it
    pub fn logical_size(&self) -> (i32, i32) {
        let (width, height) = if self.transform.is_sideways() {
            (self.mode.height, self.mode.width)
        } else {
            (self.mode.width, self.mode.height)
        };

        (
            (width as f64 / self.scale) as i32,
            (height as f64 / self.scale) as i32,
        )
    }

    pub fn rect(&self) -> Rect {
        let (w, h) = self.logical_size();
        Rect {
            x: self.x,
            y: self.y,
            w,
            h,
        }
    }

    // full sway command for this output; adaptive_sync only when asked (sway rejects it on some screens)
    pub fn command(&self, target: &str, with_adaptive_sync: bool) -> String {
        let target = quote(target);
        if !self.enabled {
            return format!("output {target} disable");
        }

        let mut command = format!(
            "output {target} mode {} position {} {} scale {} transform {}",
            self.mode.sway_arg(),
            self.x,
            self.y,
            format_scale(self.scale),
            self.transform.as_sway()
        );
        if with_adaptive_sync {
            command.push_str(if self.adaptive_sync {
                " adaptive_sync on"
            } else {
                " adaptive_sync off"
            });
        }
        command.push_str(" enable");

        command
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub name: String,
    pub make: String,
    pub model: String,
    pub serial: String,
    // sorted from the best mode down (biggest resolution, then highest refresh)
    pub modes: Vec<Mode>,
    pub adaptive_sync_supported: bool,
    // what sway runs right now
    pub current: OutputConfig,
    // what the user is editing; equals current when there are no pending changes
    pub draft: OutputConfig,
}

impl Output {
    // the name sway also accepts in `output "<make> <model> <serial>"`, stable across ports
    pub fn identifier(&self) -> String {
        format!("{} {} {}", self.make, self.model, self.serial)
    }

    pub fn is_internal(&self) -> bool {
        ["eDP", "LVDS", "DSI"]
            .iter()
            .any(|prefix| self.name.starts_with(prefix))
    }

    pub fn is_dirty(&self) -> bool {
        self.draft != self.current
    }

    pub fn title(&self) -> String {
        let model = format!("{} {}", self.make, self.model);
        if model.trim().is_empty() || self.is_internal() {
            return if self.is_internal() {
                "Built-in display".to_string()
            } else {
                self.name.clone()
            };
        }

        model.trim().to_string()
    }

    // unique resolutions in the order of the mode list
    pub fn resolutions(&self) -> Vec<Mode> {
        let mut resolutions: Vec<Mode> = Vec::new();
        for mode in &self.modes {
            if !resolutions.iter().any(|r| r.same_resolution(mode)) {
                resolutions.push(*mode);
            }
        }
        resolutions
    }

    // every refresh rate available for the resolution of `mode`
    pub fn refreshes(&self, mode: &Mode) -> Vec<Mode> {
        self.modes
            .iter()
            .filter(|m| m.same_resolution(mode))
            .copied()
            .collect()
    }

    // mode with this resolution, keeping the refresh rate if the monitor has it
    pub fn mode_for_resolution(&self, resolution: &Mode, refresh: i32) -> Mode {
        let refreshes = self.refreshes(resolution);
        refreshes
            .iter()
            .find(|m| m.refresh == refresh)
            .or(refreshes.first())
            .copied()
            .unwrap_or(*resolution)
    }
}

pub fn sort_modes(modes: &mut Vec<Mode>) {
    modes.sort_by(|a, b| {
        let area = |m: &Mode| m.width as i64 * m.height as i64;
        area(b)
            .cmp(&area(a))
            .then(b.width.cmp(&a.width))
            .then(b.refresh.cmp(&a.refresh))
    });
    modes.dedup();
}

// "1.5" instead of "1.500000"; sway and the ui both use this
pub fn format_scale(scale: f64) -> String {
    let text = format!("{scale:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

pub fn round_scale(scale: f64) -> f64 {
    ((scale / SCALE_STEP).round() * SCALE_STEP).clamp(SCALE_MIN, SCALE_MAX)
}

// sway commands are parsed like a shell line, so names with spaces need quotes
pub fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(width: i32, height: i32, scale: f64, transform: Transform) -> OutputConfig {
        OutputConfig {
            enabled: true,
            mode: Mode {
                width,
                height,
                refresh: 60000,
            },
            x: 0,
            y: 0,
            scale,
            transform,
            adaptive_sync: false,
        }
    }

    #[test]
    fn logical_size_uses_scale() {
        let c = config(3840, 2160, 1.5, Transform::Normal);
        assert_eq!(c.logical_size(), (2560, 1440));
    }

    #[test]
    fn logical_size_swaps_when_rotated() {
        let c = config(1920, 1080, 1.0, Transform::Rotate90);
        assert_eq!(c.logical_size(), (1080, 1920));
    }

    #[test]
    fn logical_size_truncates_like_wlroots() {
        let c = config(1920, 1080, 1.25, Transform::Normal);
        assert_eq!(c.logical_size(), (1536, 864));

        let c = config(1366, 768, 1.75, Transform::Normal);
        assert_eq!(c.logical_size(), (780, 438));
    }

    #[test]
    fn mode_arg_keeps_exact_refresh() {
        let mode = Mode {
            width: 1920,
            height: 1080,
            refresh: 60052,
        };
        assert_eq!(mode.sway_arg(), "1920x1080@60.052Hz");
        assert_eq!(mode.refresh_label(), "60.05 Hz");
    }

    #[test]
    fn scale_formatting() {
        assert_eq!(format_scale(1.0), "1");
        assert_eq!(format_scale(1.5), "1.5");
        assert_eq!(format_scale(1.25), "1.25");
        assert_eq!(round_scale(1.4999), 1.5);
        assert_eq!(round_scale(10.0), SCALE_MAX);
    }

    #[test]
    fn transform_round_trip() {
        for t in Transform::ALL {
            assert_eq!(Transform::from_sway(t.as_sway()), t);
        }
        assert_eq!(Transform::from_sway("weird"), Transform::Normal);
    }

    #[test]
    fn command_for_enabled_and_disabled() {
        let mut c = config(3840, 2160, 1.5, Transform::Normal);
        c.x = 1920;
        assert_eq!(
            c.command("HDMI-A-1", false),
            "output \"HDMI-A-1\" mode 3840x2160@60.000Hz position 1920 0 scale 1.5 transform normal enable"
        );
        assert!(
            c.command("HDMI-A-1", true)
                .contains(" adaptive_sync off enable")
        );

        c.enabled = false;
        assert_eq!(c.command("HDMI-A-1", false), "output \"HDMI-A-1\" disable");
    }

    #[test]
    fn quote_escapes() {
        assert_eq!(quote("Acme \"Pro\" 1"), "\"Acme \\\"Pro\\\" 1\"");
    }

    #[test]
    fn sorts_modes_best_first() {
        let m = |width, height, refresh| Mode {
            width,
            height,
            refresh,
        };
        let mut modes = vec![
            m(1920, 1080, 60000),
            m(3840, 2160, 30000),
            m(3840, 2160, 60000),
        ];
        sort_modes(&mut modes);
        assert_eq!(modes[0], m(3840, 2160, 60000));
        assert_eq!(modes[2], m(1920, 1080, 60000));
    }
}
