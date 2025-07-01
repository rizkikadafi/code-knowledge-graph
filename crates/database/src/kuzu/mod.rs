use crate::{DatabaseConnection, DatabaseResult, DatabaseRow};
use anyhow::{Error, Result};
use indexer::KuzuConnection;
use tracing::debug;

pub struct KuzuDatabaseConnection<'db> {
    connection: KuzuConnection<'db>,
}

impl<'db> KuzuDatabaseConnection<'db> {
    pub fn new(connection: KuzuConnection<'db>) -> Self {
        Self { connection }
    }
}

struct KuzuDatabaseResult {
    result: Vec<Vec<kuzu::Value>>,
    current_index: usize,
}

struct KuzuDatabaseRow {
    row: Vec<kuzu::Value>,
}

impl DatabaseRow for KuzuDatabaseRow {
    fn get_string_value(&self, index: usize) -> Result<String, Error> {
        Ok(self.row[index].to_string())
    }

    fn count(&self) -> usize {
        self.row.len()
    }
}

impl DatabaseResult for KuzuDatabaseResult {
    fn next(&mut self) -> Option<Box<dyn DatabaseRow>> {
        if self.current_index >= self.result.len() {
            return None;
        }

        let row = self.result[self.current_index].clone();
        self.current_index += 1;

        Some(Box::new(KuzuDatabaseRow { row }))
    }
}

impl<'db> DatabaseConnection for KuzuDatabaseConnection<'db> {
    fn query(
        &self,
        query: &str,
        params: serde_json::Value,
    ) -> Result<Box<dyn DatabaseResult>, Error> {
        let Some(json_params) = params.as_object() else {
            debug!("Invalid params: {:?}", params);
            return Err(anyhow::anyhow!("Invalid params: {:?}", params));
        };

        let kuzu_params = extract_kuzu_params(json_params);
        let mut prepared = self.connection.prepare(query)?;
        let result = self.connection.execute(&mut prepared, kuzu_params)?;

        Ok(Box::new(KuzuDatabaseResult {
            result: result.into_iter().collect::<Vec<_>>(),
            current_index: 0,
        }))
    }
}

fn extract_kuzu_params(
    json_params: &serde_json::Map<String, serde_json::Value>,
) -> Vec<(&str, kuzu::Value)> {
    json_params
        .iter()
        .map(|(key, value)| (key.as_str(), convert_json_to_kuzu_value(value)))
        .collect()
}

fn convert_json_to_kuzu_value(value: &serde_json::Value) -> kuzu::Value {
    match value {
        serde_json::Value::String(s) => kuzu::Value::from(s.as_str()),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                kuzu::Value::from(i)
            } else if let Some(f) = n.as_f64() {
                kuzu::Value::from(f)
            } else {
                kuzu::Value::from(0i64) // fallback
            }
        }
        serde_json::Value::Bool(b) => kuzu::Value::Bool(*b),
        serde_json::Value::Null => kuzu::Value::Null(kuzu::LogicalType::Any),
        serde_json::Value::Array(arr) => {
            let values: Vec<kuzu::Value> = arr.iter().map(convert_json_to_kuzu_value).collect();
            kuzu::Value::List(kuzu::LogicalType::String, values)
        }
        serde_json::Value::Object(_) => kuzu::Value::from(value.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use indexer::DatabaseConfig;

    use super::*;

    #[test]
    fn test_kuzu_query_with_no_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        // create a simple table called Person with name and age
        base_connection
            .execute_ddl(
                "CREATE NODE TABLE User (name STRING, age INT64 DEFAULT 0, PRIMARY KEY (name))",
            )
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {name: 'Alice', age: 35});")
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {name: 'Jane', age: 25});")
            .unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let mut result = connection
            .query("MATCH (n:User) RETURN n.name, n.age", serde_json::json!({}))
            .unwrap();

        let result_iter = result.next().unwrap();
        assert_eq!(result_iter.get_string_value(0).unwrap(), "Alice");
        assert_eq!(result_iter.get_string_value(1).unwrap(), "35");

        let result_iter = result.next().unwrap();
        assert_eq!(result_iter.get_string_value(0).unwrap(), "Jane");
        assert_eq!(result_iter.get_string_value(1).unwrap(), "25");

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_with_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        // create a simple table called Person with id, name, age and vip column
        base_connection.execute_ddl("CREATE NODE TABLE User (id INT64, name STRING, age INT64 DEFAULT 0, vip BOOLEAN DEFAULT FALSE, PRIMARY KEY (id))").unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 1, name: 'Alice', age: 35, vip: true});")
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 2, name: 'Alice', age: 20, vip: true});")
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 3, name: 'Jane', age: 25, vip: false});")
            .unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let mut result = connection.query(
            "MATCH (u:User) WHERE u.name = $name AND u.age = $age AND u.vip = $vip RETURN u.name, u.age", 
            serde_json::json!({ "name": "Alice", "age": 20, "vip": true })
        ).unwrap();

        let result_iter = result.next().unwrap();

        assert_eq!(result_iter.get_string_value(0).unwrap(), "Alice");
        assert_eq!(result_iter.get_string_value(1).unwrap(), "20");

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_with_list_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        // create a simple table called User with id, name, age and vip column
        base_connection.execute_ddl("CREATE NODE TABLE User (id INT64, name STRING, age INT64 DEFAULT 0, vip BOOLEAN DEFAULT FALSE, PRIMARY KEY (id))").unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 1, name: 'Alice', age: 35, vip: true});")
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 2, name: 'Bob', age: 20, vip: true});")
            .unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 3, name: 'Charlie', age: 25, vip: false});")
            .unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let mut result = connection
            .query(
                "MATCH (u:User) WHERE u.name IN $names RETURN u.name, u.age",
                serde_json::json!({ "names": ["Alice", "Charlie"] }),
            )
            .unwrap();

        let result_iter = result.next().unwrap();
        assert_eq!(result_iter.get_string_value(0).unwrap(), "Alice");
        assert_eq!(result_iter.get_string_value(1).unwrap(), "35");

        let result_iter = result.next().unwrap();
        assert_eq!(result_iter.get_string_value(0).unwrap(), "Charlie");
        assert_eq!(result_iter.get_string_value(1).unwrap(), "25");

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_finds_no_results() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        // create a simple table called User with id, name, age and vip column
        base_connection.execute_ddl("CREATE NODE TABLE User (id INT64, name STRING, age INT64 DEFAULT 0, vip BOOLEAN DEFAULT FALSE, PRIMARY KEY (id))").unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 1, name: 'Alice', age: 35, vip: true});")
            .unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let mut result = connection.query(
            "MATCH (u:User) WHERE u.name = $name AND u.age = $age AND u.vip = $vip RETURN u.name, u.age",
            serde_json::json!({ "name": "Alice", "age": 20, "vip": true })
        ).unwrap();

        assert!(result.next().is_none());

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_with_invalid_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        // create a simple table called User with id, name, age and vip column
        base_connection.execute_ddl("CREATE NODE TABLE User (id INT64, name STRING, age INT64 DEFAULT 0, vip BOOLEAN DEFAULT FALSE, PRIMARY KEY (id))").unwrap();
        base_connection
            .execute_ddl("CREATE (u:User {id: 1, name: 'Alice', age: 35, vip: true});")
            .unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let result = connection.query(
            "MATCH (u:User) WHERE u.name = $name AND u.age = $age AND u.vip = $vip RETURN u.name, u.age",
            serde_json::json!({ "invalid": "invalid" })
        );

        assert!(result.is_err());

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_with_invalid_query() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let result = connection.query(
            "MATCH (u:User) WHERE u.name = $name AND u.age = $age AND u.vip = $vip RETURN u.name, u.age",
            serde_json::json!({ "name": "Alice", "age": 20, "vip": true })
        );

        assert!(result.is_err());

        std::fs::remove_dir_all(temp_dir).unwrap();
    }

    #[test]
    fn test_kuzu_query_with_array_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let binding = temp_dir.path().join("test.db");
        let database_path = binding.to_str().unwrap();
        let config = DatabaseConfig::new(database_path);
        let database = KuzuConnection::create_database(config).unwrap();
        let base_connection = KuzuConnection::new(&database, database_path.to_string()).unwrap();

        let connection = KuzuDatabaseConnection {
            connection: base_connection,
        };

        let result = connection.query(
            "MATCH (u:User) WHERE u.name IN $names RETURN u.name, u.age",
            serde_json::json!([]),
        );

        assert!(result.is_err());

        std::fs::remove_dir_all(temp_dir).unwrap();
    }
}
