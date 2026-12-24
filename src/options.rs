//! The user's settings, kept as JSON in the registry.

use crate::win::wide;
use serde::{Deserialize, Serialize};
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;

pub const KEY: &str = r"SOFTWARE\CodeGator\InkInWaterScreenSaver";
const VALUE: &str = "AppOptions";
/// Far more than any settings need, in bytes.
const LARGEST: usize = 1 << 20;

/// How finely the water is simulated.
#[derive(Debug, PartialEq)]
pub struct Quality {
    pub name: &'static str,
    /// Rows in the grid the water moves on.
    pub water_rows: u32,
    /// The most rows the picture of the ink has, however large the screen.
    pub ink_rows: u32,
    /// How many times the pressure is relaxed in each step.
    pub pressure_passes: usize,
}

pub const QUALITIES: [Quality; 3] = [
    Quality {
        name: "Low",
        water_rows: 180,
        ink_rows: 720,
        pressure_passes: 16,
    },
    Quality {
        name: "Medium",
        water_rows: 270,
        ink_rows: 1080,
        pressure_passes: 22,
    },
    Quality {
        name: "High",
        water_rows: 360,
        ink_rows: 1440,
        pressure_passes: 30,
    },
];

/// The first takes each of the others in turn. The rest are in the order of `ink::INKS`.
pub const PALETTES: [&str; 5] = [
    "Take turns",
    "Indigo, crimson and gold",
    "Lagoon",
    "Orchid",
    "Ember",
];

/// How long each set of colors stays when they take turns, in seconds.
pub const TURNS: [(&str, u32); 4] = [
    ("1 minute", 60),
    ("2\u{bd} minutes", 150),
    ("5 minutes", 300),
    ("10 minutes", 600),
];

pub const SWIRLS: std::ops::RangeInclusive<i32> = 1..=5;

pub const HOT_SECONDS: std::ops::RangeInclusive<i32> = 1..=10;

/// The corners that can start the screen saver, with their names.
pub const CORNERS: [(&str, Corner); 5] = [
    ("Off", Corner::Off),
    ("Top left", Corner::TopLeft),
    ("Top right", Corner::TopRight),
    ("Bottom left", Corner::BottomLeft),
    ("Bottom right", Corner::BottomRight),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Corner {
    Off,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

fn corner_named(name: &str) -> Corner {
    CORNERS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(Corner::Off, |&(_, corner)| corner)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Options {
    /// The name of one of `QUALITIES`.
    pub quality: String,
    /// One of the names in `PALETTES`.
    pub colors: String,
    /// One of the times in `TURNS`.
    pub turn_seconds: u32,
    /// From calm to lively.
    pub swirl: i32,
    /// One of the names in `CORNERS`.
    pub hot_corner: String,
    /// How long the mouse rests in the corner before the saver starts.
    pub hot_seconds: i32,
    /// One of the names in `CORNERS`: while the mouse rests here, the screen saver does not start.
    pub block_corner: String,
    /// Whether the hot corner leaves things alone while a program is full screen, a presentation
    /// is on, or Windows has notifications turned off.
    pub spare_busy: bool,
    /// Whether the screen saver is dimmer, and does less work, while the computer runs on its
    /// battery.
    pub battery_saver: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quality: "High".to_string(),
            colors: PALETTES[0].to_string(),
            turn_seconds: 150,
            swirl: 3,
            hot_corner: "Off".to_string(),
            hot_seconds: 3,
            block_corner: "Off".to_string(),
            spare_busy: true,
            battery_saver: true,
        }
    }
}

impl Options {
    /// Reads JSON, falling back to the default for each setting that is missing or unusable, so
    /// that one bad value does not take the rest with it.
    pub fn from_json(json: &str) -> Self {
        let mut options = Self::default();
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str(json) else {
            return options;
        };
        fn take<T: serde::de::DeserializeOwned>(
            map: &serde_json::Map<String, serde_json::Value>,
            name: &str,
            slot: &mut T,
        ) {
            if let Some(value) = map.get(name).and_then(|v| T::deserialize(v).ok()) {
                *slot = value;
            }
        }
        take(&map, "Quality", &mut options.quality);
        take(&map, "Colors", &mut options.colors);
        take(&map, "TurnSeconds", &mut options.turn_seconds);
        take(&map, "Swirl", &mut options.swirl);
        take(&map, "HotCorner", &mut options.hot_corner);
        take(&map, "HotSeconds", &mut options.hot_seconds);
        take(&map, "BlockCorner", &mut options.block_corner);
        take(&map, "SpareBusy", &mut options.spare_busy);
        take(&map, "BatterySaver", &mut options.battery_saver);
        options.hot_seconds = options
            .hot_seconds
            .clamp(*HOT_SECONDS.start(), *HOT_SECONDS.end());
        options.swirl = options.swirl.clamp(*SWIRLS.start(), *SWIRLS.end());
        if !TURNS.iter().any(|&(_, s)| s == options.turn_seconds) {
            options.turn_seconds = Self::default().turn_seconds;
        }
        options
    }

    pub fn corner(&self) -> Corner {
        corner_named(&self.hot_corner)
    }

    pub fn blocking_corner(&self) -> Corner {
        corner_named(&self.block_corner)
    }

    pub fn quality(&self) -> &'static Quality {
        QUALITIES
            .iter()
            .find(|q| q.name == self.quality)
            .unwrap_or(&QUALITIES[2])
    }

    /// Which of `ink::INKS` to keep to, or none to take turns.
    pub fn palette(&self) -> Option<usize> {
        PALETTES
            .iter()
            .position(|&name| name == self.colors)
            .and_then(|i| i.checked_sub(1))
    }

    pub fn turn_name(&self) -> &'static str {
        TURNS
            .iter()
            .find(|&&(_, s)| s == self.turn_seconds)
            .map_or(TURNS[1].0, |&(name, _)| name)
    }

    pub fn load() -> Self {
        Self::stored(KEY).unwrap_or_default()
    }

    /// What is saved under a registry key of the user's, if anything.
    pub fn stored(key: &str) -> Option<Self> {
        let (key, value) = (wide(key), wide(VALUE));
        // Ask how large the value is first, so that none is cut off.
        let mut bytes = 0u32;
        // SAFETY: The strings are NUL terminated. No buffer is given, so only the size is written,
        // to `bytes`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                null_mut(),
                &mut bytes,
            )
        };
        if status != 0 || bytes as usize > LARGEST {
            return None;
        }
        let mut buffer = vec![0u16; bytes as usize / 2 + 1];
        bytes = (buffer.len() * 2) as u32;
        // SAFETY: The strings are NUL terminated, and `bytes` is the size of `buffer`, so the value
        // cannot overrun it.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let text = String::from_utf16_lossy(&buffer[..(bytes as usize / 2).min(buffer.len())]);
        Some(Self::from_json(text.trim_end_matches('\0')))
    }

    pub fn save(&self) -> std::io::Result<()> {
        let json = wide(&serde_json::to_string(self)?);
        let (key, value) = (wide(KEY), wide(VALUE));
        let mut handle: HKEY = null_mut();
        // SAFETY: The string is NUL terminated, and `handle` is a local for the call to fill.
        let mut status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                0,
                null(),
                0,
                KEY_WRITE,
                null(),
                &mut handle,
                null_mut(),
            )
        };
        if status == 0 {
            // SAFETY: `handle` was just opened, and the size is that of `json` in bytes.
            status = unsafe {
                RegSetValueExW(
                    handle,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    json.as_ptr().cast(),
                    size_of_val(json.as_slice()) as u32,
                )
            };
            // SAFETY: `handle` is open, and is not used again.
            unsafe { RegCloseKey(handle) };
        }
        match status {
            0 => Ok(()),
            code => Err(std::io::Error::from_raw_os_error(code as i32)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let json = concat!(
            r#"{"Quality":"Low","Colors":"Lagoon","TurnSeconds":300,"Swirl":5,"#,
            r#""HotCorner":"Top right","HotSeconds":4,"BlockCorner":"Bottom left","#,
            r#""SpareBusy":false,"BatterySaver":false}"#
        );
        let options = Options::from_json(json);
        assert_eq!(options.corner(), Corner::TopRight);
        assert_eq!(options.blocking_corner(), Corner::BottomLeft);
        assert!(!options.spare_busy && !options.battery_saver);
        assert_eq!(options.quality().name, "Low");
        assert_eq!(options.palette(), Some(1));
        assert_eq!(options.turn_name(), "5 minutes");
        assert_eq!(serde_json::to_string(&options).unwrap(), json);
    }

    #[test]
    fn survives_bad_values() {
        assert_eq!(Options::from_json(""), Options::default());
        assert_eq!(Options::from_json("not json"), Options::default());
        let options =
            Options::from_json(r#"{"Quality":"Ultra","Colors":7,"TurnSeconds":1,"Swirl":99}"#);
        assert_eq!(options.quality().name, "High");
        assert_eq!(options.palette(), None);
        assert_eq!(options.turn_seconds, 150);
        assert_eq!(options.swirl, 5);
    }
}
