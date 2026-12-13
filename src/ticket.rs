use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub name: String,
    pub checked: usize,
    pub total: usize,
}

impl Ticket {
    pub fn parse(path: &Path, content: &str) -> Self {
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Unknown ticket")
            .to_owned();

        let mut checked = 0;
        let mut total = 0;

        for line in content.lines() {
            let line = line.trim();

            if line.starts_with("- [x]")
                || line.starts_with("- [X]")
                || line.starts_with("* [x]")
                || line.starts_with("* [X]")
            {
                checked += 1;
                total += 1;
            } else if line.starts_with("- [ ]") || line.starts_with("* [ ]") {
                total += 1;
            }
        }

        Self {
            name,
            checked,
            total,
        }
    }

    pub fn is_completed(&self) -> bool {
        self.total > 0 && self.checked == self.total
    }
}
