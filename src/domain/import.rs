use serde::Deserialize;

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

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum CategoryImportFile {
    Questions(Vec<CategoryImportQuestion>),
    Wrapped {
        questions: Vec<CategoryImportQuestion>,
    },
}

impl CategoryImportFile {
    pub fn into_questions(self) -> Vec<CategoryImportQuestion> {
        match self {
            Self::Questions(questions) | Self::Wrapped { questions } => questions,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CategoryImportQuestion {
    #[serde(default)]
    pub category: Option<String>,
    pub prompt: String,
    #[serde(default)]
    pub explanation: String,
    pub options: Vec<ImportOption>,
}

impl CategoryImportQuestion {
    pub fn into_question(self, category: &str) -> ImportQuestion {
        ImportQuestion {
            category: category.to_owned(),
            prompt: self.prompt,
            explanation: self.explanation,
            options: self.options,
        }
    }
}
