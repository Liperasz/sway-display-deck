use crate::Result;
use crate::model::quote;
use crate::persist::{Saved, targets};
use crate::sway::Sway;

// called by sway's bindswitch when the lid closes: turns the built-in screen off only when docked
pub fn close() -> Result<()> {
    let mut sway = Sway::connect()?;
    let outputs = sway.outputs(&Saved::default())?;

    let Some(internal) = outputs.iter().find(|o| o.is_internal()) else {
        return Ok(());
    };
    let external_on = outputs
        .iter()
        .any(|o| !o.is_internal() && o.current.enabled);

    // without another screen we would end up with nothing on; elogind suspends in that case
    if internal.current.enabled && external_on {
        sway.run(&format!("output {} disable", quote(&internal.name)))?;
    }

    Ok(())
}

// sway still remembers the saved mode, scale and position, so enabling is enough
pub fn open() -> Result<()> {
    let mut sway = Sway::connect()?;
    let saved = Saved::load().unwrap_or_default();
    let outputs = sway.outputs(&saved)?;

    for (output, target) in outputs.iter().zip(targets(&outputs)) {
        // a screen the user turned off in the app stays off
        let wanted = saved.outputs.get(&target).is_none_or(|s| s.config.enabled);
        if output.is_internal() && !output.current.enabled && wanted {
            sway.run(&format!("output {} enable", quote(&output.name)))?;
        }
    }

    Ok(())
}
