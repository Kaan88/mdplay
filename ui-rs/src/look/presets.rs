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
    signature: Option<Signature>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Signature {
    Legacy(u64),
    Appearance(u64),
}

impl Reference {
    pub fn available(&self) -> bool {
        !self.name.is_empty() && self.file.as_ref().is_none_or(|p| p.is_file())
    }

    pub fn read(&mut self, key: &str, value: &str) -> bool {
        match key {
            "preset" => self.name = value.to_owned(),
            "preset-file" => self.file = (!value.is_empty()).then(|| PathBuf::from(value)),
            "preset-signature" => {
                self.signature = if let Some(hex) = value.strip_prefix("appearance-v1:") {
                    u64::from_str_radix(hex, 16).ok().map(Signature::Appearance)
                } else {
                    u64::from_str_radix(value, 16).ok().map(Signature::Legacy)
                };
            }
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
            let value = match signature {
                Signature::Legacy(hash) => format!("{hash:016x}"),
                Signature::Appearance(hash) => format!("appearance-v1:{hash:016x}"),
            };
            pairs.push(("preset-signature".into(), value));
        }
    }
}

impl Look {
    pub(crate) fn remember_preset(&mut self, name: String, file: Option<PathBuf>) {
        self.preset = Reference {
            name,
            file,
            signature: Some(Signature::Appearance(self.preset_signature())),
        };
    }

    pub(crate) fn preset_label(&self, available: bool) -> String {
        if !available || self.preset.name.is_empty() {
            "Custom".into()
        } else if self.preset.signature == Some(Signature::Appearance(self.preset_signature())) {
            self.preset.name.clone()
        } else {
            format!("{} (modified)", self.preset.name)
        }
    }

    pub(super) fn upgrade_preset_signature(&mut self) {
        if let Some(Signature::Legacy(hash)) = self.preset.signature
            && hash == signature(&self.preset_text())
        {
            self.preset.signature = Some(Signature::Appearance(self.preset_signature()));
        }
    }

    fn preset_signature(&self) -> u64 {
        let pairs = self.look_pairs(None);
        signature(&super::appearance::to_text(
            "mdplay-look-appearance",
            1,
            &pairs,
        ))
    }
}

fn signature(text: &str) -> u64 {
    text.bytes().fold(0xcbf29ce484222325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_appearance_changes_modify_a_preset() {
        let look = built_in(0, &Look::default()).unwrap();
        let text = look.to_text();
        let mut edited = Look::parse(&format!(
            "{text}window-close close-hides\ntray-icon always\nstatus-format New status\n\
             title-format New title\ntray-format New tooltip\nhosted-controls off\n\
             future-file-key retained\n"
        ));
        assert_ne!(edited.window, look.window);
        assert!(edited.preset_text().contains("future-file-key retained"));
        assert_eq!(edited.preset_label(true), "Default");
        edited.base.scheme = Scheme::Light;
        assert_eq!(edited.preset_label(true), "Default (modified)");
    }

    #[test]
    fn a_matching_legacy_signature_is_upgraded_before_later_edits() {
        let look = Look::default();
        let legacy = signature(&look.preset_text());
        let mut loaded = Look::parse(&format!(
            "{}preset Paper\npreset-signature {legacy:016x}\n",
            look.to_text()
        ));
        assert_eq!(loaded.preset_label(true), "Paper");
        loaded.hosted_panel_style = false;
        assert_eq!(loaded.preset_label(true), "Paper");
    }
}
