//! Named looks, their saved identity, and the bounded list of file names for the dialog.

use super::{Look, Scheme, Speed};
use mdshared_app::backdrop::Backdrop;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) const MAX_FILES: usize = 48;
pub(crate) const BUILT_INS: [&str; 5] = ["Default", "Light", "Warm", "Cool", "Solid"];

pub(crate) fn built_in(index: usize, current: &Look) -> Option<Look> {
    let mut next = Look::reset_for(current);
    next.base.scheme = match index {
        0 | 4 => Scheme::Dark,
        1 => Scheme::Light,
        2 => Scheme::Warm,
        3 => Scheme::Cool,
        _ => return None,
    };
    if index == 4 {
        next.backdrop = Backdrop::Off;
        next.base.motion = Speed::Off;
    }
    next.remember_preset(BUILT_INS[index].into(), None);
    Some(next)
}

pub(crate) fn folder() -> Option<PathBuf> {
    Some(
        PathBuf::from(crate::host::profile_path()?)
            .join("mdplay")
            .join("looks"),
    )
}

pub(crate) fn list(folder: &Path) -> Vec<String> {
    let Ok(entries) = folder.read_dir() else {
        return Vec::new();
    };
    let mut names = BTreeSet::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("mdlook"))
            && entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            names.insert(name);
            if names.len() > MAX_FILES {
                names.pop_last();
            }
        }
    }
    names.into_iter().collect()
}

pub(crate) fn name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reference {
    pub name: String,
    pub file: Option<PathBuf>,
    signature: Option<u64>,
}

impl Reference {
    pub fn available(&self) -> bool {
        !self.name.is_empty() && self.file.as_ref().is_none_or(|p| p.is_file())
    }

    pub fn read(&mut self, key: &str, value: &str) -> bool {
        match key {
            "preset" => self.name = value.to_owned(),
            "preset-file" => self.file = (!value.is_empty()).then(|| PathBuf::from(value)),
            "preset-signature" => self.signature = u64::from_str_radix(value, 16).ok(),
            _ => return false,
        }
        true
    }

    pub fn write(&self, pairs: &mut Vec<(String, String)>) {
        if self.name.is_empty() {
            return;
        }
        pairs.push(("preset".into(), self.name.clone()));
        if let Some(path) = &self.file {
            pairs.push(("preset-file".into(), path.to_string_lossy().into_owned()));
        }
        if let Some(signature) = self.signature {
            pairs.push(("preset-signature".into(), format!("{signature:016x}")));
        }
    }
}

impl Look {
    pub(crate) fn remember_preset(&mut self, name: String, file: Option<PathBuf>) {
        self.preset = Reference {
            name,
            file,
            signature: Some(self.preset_signature()),
        };
    }

    pub(crate) fn preset_label(&self, available: bool) -> String {
        if !available || self.preset.name.is_empty() {
            "Custom".into()
        } else if self.preset.signature == Some(self.preset_signature()) {
            self.preset.name.clone()
        } else {
            format!("{} (modified)", self.preset.name)
        }
    }

    fn preset_signature(&self) -> u64 {
        // FNV-1a over the file form, with every behaviour key and without the reference itself.
        self.preset_text()
            .bytes()
            .fold(0xcbf29ce484222325, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            })
    }
}
