//! Placeholder for OSes without a backend yet (macOS, Linux). It compiles, so the
//! app still builds there, but recording reports "not supported".

use std::sync::mpsc::Sender;

use super::{Input, InputWatcher, WatchError, Watching};

pub struct Backend;

impl InputWatcher for Backend {
    fn platform(&self) -> &'static str {
        "unsupported"
    }

    fn watch(&self, _tx: Sender<Input>) -> Result<Watching, WatchError> {
        Err(WatchError::NotSupported)
    }
}
