#[derive(Debug, Clone)]
pub struct QuestionOption {
    pub id: i64,
    pub label: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Question {
    pub id: i64,
    pub category: String,
    pub prompt: String,
    pub options: Vec<QuestionOption>,
}
