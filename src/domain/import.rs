use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ImportPackage {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub questions: Vec<ImportQuestion>,
}

#[derive(Debug, Deserialize)]
pub struct ImportQuestion {
    pub category: String,
    pub prompt: String,
    #[serde(default)]
    pub explanation: String,
    pub options: Vec<ImportOption>,
}

#[derive(Debug, Deserialize)]
pub struct ImportOption {
    pub label: String,
    pub text: String,
    #[serde(default)]
    pub is_correct: bool,
    pub tkp_score: Option<i64>,
}
