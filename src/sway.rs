use std::sync::mpsc::Sender;
use std::thread;

use serde::Deserialize;

use crate::Result;
use crate::ipc::{self, Connection};
use crate::model::{Mode, Output, OutputConfig, Transform, sort_modes};
use crate::persist::Saved;

// only the fields we need from `swaymsg -t get_outputs`
#[derive(Deserialize)]
struct RawOutput {
    name: String,
    #[serde(default)]
    make: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    serial: String,
    active: bool,
    #[serde(default)]
    non_desktop: bool,
    #[serde(default)]
    modes: Vec<RawMode>,
    current_mode: Option<RawMode>,
    rect: RawRect,
    scale: Option<f64>,
    transform: Option<String>,
    adaptive_sync_status: Option<String>,
}

#[derive(Deserialize, Clone, Copy)]
struct RawMode {
    width: i32,
    height: i32,
    refresh: i32,
}

#[derive(Deserialize)]
struct RawRect {
    x: i32,
    y: i32,
}

#[derive(Deserialize)]
struct CommandReply {
    success: bool,
    error: Option<String>,
}

impl From<RawMode> for Mode {
    fn from(raw: RawMode) -> Self {
        Mode {
            width: raw.width,
            height: raw.height,
            refresh: raw.refresh,
        }
    }
}

pub struct Sway {
    connection: Connection,
}

impl Sway {
    pub fn connect() -> Result<Self> {
        Ok(Self {
            connection: Connection::connect()?,
        })
    }

    pub fn outputs(&mut self, saved: &Saved) -> Result<Vec<Output>> {
        let body = self.connection.request(ipc::GET_OUTPUTS, "")?;
        let raw: Vec<RawOutput> = serde_json::from_slice(&body)?;

        // vr headsets and similar are not part of the desktop
        let mut outputs: Vec<Output> = raw
            .into_iter()
            .filter(|o| !o.non_desktop)
            .map(|o| convert(o, saved))
            .collect();
        place_unknown_disabled(&mut outputs);

        Ok(outputs)
    }

    // runs one or more commands separated by `;`, joining sway's error messages
    pub fn run(&mut self, command: &str) -> Result<()> {
        let body = self.connection.request(ipc::RUN_COMMAND, command)?;
        let replies: Vec<CommandReply> = serde_json::from_slice(&body)?;

        let errors: Vec<String> = replies
            .into_iter()
            .filter(|r| !r.success)
            .map(|r| r.error.unwrap_or_else(|| "unknown error".to_string()))
            .collect();
        if !errors.is_empty() {
            return Err(errors.join("; ").into());
        }

        Ok(())
    }
}

fn convert(raw: RawOutput, saved: &Saved) -> Output {
    let mut modes: Vec<Mode> = raw.modes.iter().map(|m| Mode::from(*m)).collect();
    sort_modes(&mut modes);

    let identifier = format!("{} {} {}", raw.make, raw.model, raw.serial);
    let remembered = saved
        .outputs
        .get(&identifier)
        .or(saved.outputs.get(&raw.name));

    // a disabled output reports no mode or scale, so we use what was saved (or the best mode)
    let current = match (raw.active, raw.current_mode) {
        (true, Some(mode)) => OutputConfig {
            enabled: true,
            mode: mode.into(),
            x: raw.rect.x,
            y: raw.rect.y,
            scale: raw.scale.filter(|s| *s > 0.0).unwrap_or(1.0),
            transform: Transform::from_sway(raw.transform.as_deref().unwrap_or("normal")),
            adaptive_sync: raw.adaptive_sync_status.as_deref() == Some("enabled"),
        },
        _ => {
            let mut config = remembered
                .map(|r| r.config.clone())
                .unwrap_or(OutputConfig {
                    enabled: false,
                    mode: modes.first().copied().unwrap_or(Mode {
                        width: 1920,
                        height: 1080,
                        refresh: 60000,
                    }),
                    // marks "no saved position", fixed by place_unknown_disabled
                    x: i32::MIN,
                    y: 0,
                    scale: 1.0,
                    transform: Transform::Normal,
                    adaptive_sync: false,
                });
            config.enabled = false;
            config
        }
    };

    Output {
        name: raw.name,
        make: raw.make,
        model: raw.model,
        serial: raw.serial,
        modes,
        adaptive_sync_supported: remembered.is_none_or(|r| r.adaptive_sync_supported),
        draft: current.clone(),
        current,
    }
}

// a disabled screen we never saw before goes to the right of the others when enabled
fn place_unknown_disabled(outputs: &mut [Output]) {
    let right = outputs
        .iter()
        .filter(|o| o.current.enabled)
        .map(|o| o.current.rect().right())
        .max()
        .unwrap_or(0);

    for output in outputs.iter_mut() {
        if output.current.x == i32::MIN {
            output.current.x = right;
            output.draft.x = right;
        }
    }
}

// tells the ui (through `tx`) every time a screen is plugged, unplugged or changed
pub fn watch_outputs(tx: Sender<()>) -> Result<()> {
    let mut connection = Connection::connect()?;
    let reply = connection.request(ipc::SUBSCRIBE, r#"["output"]"#)?;
    let reply: CommandReply = serde_json::from_slice(&reply)?;
    if !reply.success {
        return Err("sway refused the output event subscription".into());
    }

    thread::spawn(move || {
        while connection.receive().is_ok() {
            if tx.send(()).is_err() {
                break;
            }
        }
    });

    Ok(())
}
