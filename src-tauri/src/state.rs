use crate::store::Store;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub struct AppState {
    pub store: Store,
    /// Script shown in the prompter.
    pub current: Mutex<Option<String>>,
    /// Click-through mode for the prompter window.
    pub locked: Mutex<bool>,
    /// Last known prompter geometry (logical px), saved when the window closes.
    pub geometry: Mutex<Option<Geometry>>,
    pub hotkey_errors: Mutex<Vec<String>>,
    pub voice: Mutex<Option<crate::voice::Session>>,
    pub downloading: Mutex<Option<String>>,
    pub docked: Mutex<bool>,
    pub remote: Mutex<Option<crate::remote::Remote>>,
    pub recordings: crate::recorder::Recordings,
}

impl AppState {
    pub fn new(store: Store) -> Self {
        AppState {
            store,
            current: Mutex::new(None),
            locked: Mutex::new(false),
            geometry: Mutex::new(None),
            hotkey_errors: Mutex::new(Vec::new()),
            voice: Mutex::new(None),
            downloading: Mutex::new(None),
            docked: Mutex::new(false),
            remote: Mutex::new(None),
            recordings: Default::default(),
        }
    }
}
