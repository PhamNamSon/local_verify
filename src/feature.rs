use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub fn latest_feature(project_path: &Path) -> Result<PathBuf> {
    let features_dir = project_path.join(".design/features");

    let entries = fs::read_dir(&features_dir).context("Unable to read .design/features/")?;

    entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;

            let (prefix, _) = name.split_once('-')?;
            let number = prefix.parse::<u32>().ok()?;

            Some((number, entry.path()))
        })
        .max_by_key(|(number, _)| *number)
        .map(|(_, path)| path)
        .context("No feature directory found in .design/features/")
}
