use crate::{DatabaseResult, DatabaseRow};
use anyhow::{Error, anyhow};

pub struct MockDatabaseRow {
    pub values: Vec<String>,
}

impl DatabaseRow for MockDatabaseRow {
    fn get_string_value(&self, index: usize) -> Result<String, Error> {
        self.values
            .get(index)
            .cloned()
            .ok_or_else(|| anyhow!("Index {} out of bounds", index))
    }

    fn count(&self) -> usize {
        self.values.len()
    }
}

pub struct MockDatabaseResult {
    pub column_names: Vec<String>,
    pub rows: std::vec::IntoIter<Box<dyn DatabaseRow>>,
}

impl MockDatabaseResult {
    pub fn new(column_names: Vec<String>, data: Vec<Vec<String>>) -> Self {
        let rows: Vec<Box<dyn DatabaseRow>> = data
            .into_iter()
            .map(|values| Box::new(MockDatabaseRow { values }) as Box<dyn DatabaseRow>)
            .collect();

        Self {
            column_names,
            rows: rows.into_iter(),
        }
    }
}

impl DatabaseResult for MockDatabaseResult {
    fn get_column_names(&self) -> &Vec<String> {
        &self.column_names
    }

    fn next(&mut self) -> Option<Box<dyn DatabaseRow>> {
        self.rows.next()
    }
}

pub struct FailingJsonMockRow;

impl DatabaseRow for FailingJsonMockRow {
    fn get_string_value(&self, _index: usize) -> Result<String, Error> {
        Err(anyhow!("JSON conversion failure"))
    }

    fn count(&self) -> usize {
        1
    }
}

pub struct FailingJsonMockResult {
    pub column_names: Vec<String>,
    pub returned_row: bool,
}

impl Default for FailingJsonMockResult {
    fn default() -> Self {
        Self::new()
    }
}

impl FailingJsonMockResult {
    pub fn new() -> Self {
        Self {
            column_names: vec!["test_col".to_string()],
            returned_row: false,
        }
    }
}

impl DatabaseResult for FailingJsonMockResult {
    fn get_column_names(&self) -> &Vec<String> {
        &self.column_names
    }

    fn next(&mut self) -> Option<Box<dyn DatabaseRow>> {
        if self.returned_row {
            None
        } else {
            self.returned_row = true;
            Some(Box::new(FailingJsonMockRow))
        }
    }
}
