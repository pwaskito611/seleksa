use anyhow::Result;

use crate::infrastructure::database::Database;

pub fn create(database: &Database, name: &str, description: &str) -> Result<i64> {
    database.create_package(name, description)
}

pub fn list(database: &Database) -> Result<Vec<crate::domain::PackageSummary>> {
    database.package_list()
}
