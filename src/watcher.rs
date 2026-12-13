use anyhow::Result;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::ticket::Ticket;

#[derive(Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub files: BTreeMap<PathBuf, String>,
}

impl Snapshot {
    pub fn tickets(&self) -> Vec<Ticket> {
        self.files
            .iter()
            .filter(|(path, _)| {
                // TODO: Match the actual ticket directory structure.
                path.components()
                    .any(|component| component.as_os_str() == "tickets")
            })
            .map(|(path, content)| Ticket::parse(path, content))
            .collect()
    }
}

pub struct Watcher {
    directory: PathBuf,
}

impl Watcher {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    pub fn snapshot(&self) -> Result<Snapshot> {
        let mut files = BTreeMap::new();

        Self::read_directory(&self.directory, &mut files)?;

        Ok(Snapshot { files })
    }

    fn read_directory(directory: &Path, files: &mut BTreeMap<PathBuf, String>) -> Result<()> {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            let file_type = entry.file_type()?;

            if file_type.is_dir() {
                Self::read_directory(&path, files)?;
            } else if file_type.is_file()
                && path.extension().and_then(|ext| ext.to_str()) == Some("md")
            {
                let content = fs::read_to_string(&path)?;

                files.insert(path, content);
            }
        }

        Ok(())
    }
}
