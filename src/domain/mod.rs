use serde::{Deserialize, Serialize};

pub mod import;
pub mod question;
pub mod result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    TWK,
    TIU,
    TKP,
}

impl Category {
    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "TWK" => Some(Self::TWK),
            "TIU" => Some(Self::TIU),
            "TKP" => Some(Self::TKP),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PackageSummary {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub twk: i64,
    pub tiu: i64,
    pub tkp: i64,
    pub created_at: String,
}

impl PackageSummary {
    pub fn total(&self) -> i64 {
        self.twk + self.tiu + self.tkp
    }

    pub fn is_complete(&self) -> bool {
        self.twk == 30 && self.tiu == 35 && self.tkp == 45
    }
}
