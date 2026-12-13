#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CiStatus {
    Pending,
    Running,
    Passed,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiJob {
    pub name: String,
    pub status: CiStatus,
}

impl CiJob {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: CiStatus::Pending,
        }
    }
}
