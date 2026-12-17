#[derive(Debug, Clone, Default)]
pub struct Evaluation {
    pub twk_score: i64,
    pub tiu_score: i64,
    pub tkp_score: i64,
    pub total_score: i64,
    pub correct_count: i64,
    pub wrong_count: i64,
    pub unanswered_count: i64,
}
