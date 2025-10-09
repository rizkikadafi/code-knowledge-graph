//! Column transformation utilities for converting raw Delta Lake values into human-readable formats.
//!
//! This module provides a reusable framework for transforming columns during the indexing process:
//! - Integer codes to human-readable strings (e.g., visibility_level: 20 -> "public")
//! - Timestamp strings to ISO 8601 datetime strings
//! - Building hierarchical paths from parent relationships

use anyhow::{Context, Result};
use database::schema::types::{ColumnDefinition, NodeTable, RelationshipTable};
use deltalake::arrow::array::{Array, Int64Array, StringArray, TimestampMicrosecondArray};
use deltalake::arrow::datatypes::{DataType, Field, Schema, TimeUnit};
use deltalake::arrow::record_batch::RecordBatch;
use std::collections::HashMap;
use std::sync::Arc;

/// Defines a mapping from integer codes to human-readable string values
#[derive(Debug, Clone)]
pub struct IntToStringMapping {
    pub column_name: &'static str,
    pub mappings: HashMap<i64, &'static str>,
    pub default_value: &'static str,
}

impl IntToStringMapping {
    /// Create a new integer-to-string mapping
    pub fn new(
        column_name: &'static str,
        mappings: Vec<(i64, &'static str)>,
        default_value: &'static str,
    ) -> Self {
        Self {
            column_name,
            mappings: mappings.into_iter().collect(),
            default_value,
        }
    }

    /// Apply this mapping to a RecordBatch, replacing the integer column with string values
    pub fn apply(&self, batch: RecordBatch) -> Result<RecordBatch> {
        let schema = batch.schema();
        let column_index = schema
            .index_of(self.column_name)
            .with_context(|| format!("Column '{}' not found in batch", self.column_name))?;

        // Get the integer column
        let int_column = batch
            .column(column_index)
            .as_any()
            .downcast_ref::<Int64Array>()
            .with_context(|| format!("Column '{}' is not an Int64Array", self.column_name))?;

        // Transform to strings
        let string_values: Vec<Option<String>> = int_column
            .iter()
            .map(|opt_val| {
                opt_val.map(|val| {
                    self.mappings
                        .get(&val)
                        .unwrap_or(&self.default_value)
                        .to_string()
                })
            })
            .collect();

        let string_column = Arc::new(StringArray::from(string_values));

        // Build new schema with the column as String
        let new_fields: Vec<Field> = schema
            .fields()
            .iter()
            .enumerate()
            .map(|(i, field)| {
                if i == column_index {
                    Field::new(field.name(), DataType::Utf8, field.is_nullable())
                } else {
                    field.as_ref().clone()
                }
            })
            .collect();

        let new_schema = Arc::new(Schema::new(new_fields));

        // Build new columns
        let mut new_columns: Vec<Arc<dyn Array>> = Vec::new();
        for i in 0..batch.num_columns() {
            if i == column_index {
                new_columns.push(string_column.clone());
            } else {
                new_columns.push(batch.column(i).clone());
            }
        }

        RecordBatch::try_new(new_schema, new_columns).context("Failed to create transformed batch")
    }
}

/// Defines a timestamp column transformation from GitLab's string format to ISO 8601
#[derive(Debug, Clone)]
pub struct TimestampTransformation {
    pub column_name: &'static str,
}

impl TimestampTransformation {
    /// Create a new timestamp transformation
    pub fn new(column_name: &'static str) -> Self {
        Self { column_name }
    }

    /// Parse GitLab's timestamp format: "seconds_nanoseconds" (e.g., "1758217776_178863000")
    /// Convert to ISO 8601: "2025-10-07T12:34:56.178863Z"
    fn parse_timestamp(value: &str) -> Option<i64> {
        let parts: Vec<&str> = value.split('_').collect();
        if parts.len() != 2 {
            return None;
        }

        let seconds: i64 = parts[0].parse().ok()?;
        let nanos: u32 = parts[1].parse().ok()?;

        // Use chrono to convert to ISO 8601
        use chrono::{DateTime, Utc};
        let dt = DateTime::<Utc>::from_timestamp(seconds, nanos)?;
        Some(dt.timestamp_micros())
    }

    /// Apply this transformation to a RecordBatch, replacing the timestamp string column
    pub fn apply(&self, batch: RecordBatch) -> Result<RecordBatch> {
        let schema = batch.schema();
        let column_index = schema
            .index_of(self.column_name)
            .with_context(|| format!("Column '{}' not found in batch", self.column_name))?;

        // Get the string column
        let field = schema.field(column_index);
        if matches!(field.data_type(), DataType::Timestamp(_, _)) {
            return Ok(batch);
        }

        let string_column = batch.column(column_index).as_any();
        let parsed_values: Vec<Option<i64>> =
            if let Some(col) = string_column.downcast_ref::<StringArray>() {
                col.iter()
                    .map(|opt_val| opt_val.and_then(Self::parse_timestamp))
                    .collect()
            } else {
                return Ok(batch);
            };

        let timestamp_column: Arc<dyn Array> =
            Arc::new(TimestampMicrosecondArray::from(parsed_values));

        let new_fields: Vec<Field> = schema
            .fields()
            .iter()
            .enumerate()
            .map(|(i, field)| {
                if i == column_index {
                    Field::new(
                        field.name(),
                        DataType::Timestamp(TimeUnit::Microsecond, None),
                        field.is_nullable(),
                    )
                } else {
                    field.as_ref().clone()
                }
            })
            .collect();

        let new_schema = Arc::new(Schema::new(new_fields));
        let mut new_columns: Vec<Arc<dyn Array>> = Vec::with_capacity(batch.num_columns());
        for i in 0..batch.num_columns() {
            if i == column_index {
                new_columns.push(timestamp_column.clone());
            } else {
                new_columns.push(batch.column(i).clone());
            }
        }

        RecordBatch::try_new(new_schema, new_columns).context("Failed to create transformed batch")
    }
}

/// A single transformation operation that can be applied to a RecordBatch
pub enum Transformation {
    IntToString(IntToStringMapping),
    Timestamp(TimestampTransformation),
    // Note: Hierarchical path building cannot be done at RecordBatch level
    // It requires cross-batch joins and must be done at the DataFrame level
}

impl Transformation {
    /// Apply this transformation to a RecordBatch
    pub fn apply(&self, batch: RecordBatch) -> Result<RecordBatch> {
        match self {
            Transformation::IntToString(mapping) => mapping.apply(batch),
            Transformation::Timestamp(transformation) => transformation.apply(batch),
        }
    }

    /// Check if this transformation applies to the given batch (i.e., column exists)
    pub fn applies_to(&self, batch: &RecordBatch) -> bool {
        let column_name = match self {
            Transformation::IntToString(mapping) => mapping.column_name,
            Transformation::Timestamp(transformation) => transformation.column_name,
        };
        batch.schema().index_of(column_name).is_ok()
    }
}

/// A pipeline of transformations that can be applied to record batches
#[derive(Default)]
pub struct TransformationPipeline {
    transformations: Vec<Transformation>,
}

impl TransformationPipeline {
    /// Create a new empty transformation pipeline
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a transformation to the pipeline
    pub fn add(mut self, transformation: Transformation) -> Self {
        self.transformations.push(transformation);
        self
    }

    /// Add an int-to-string mapping transformation
    pub fn add_int_to_string(
        self,
        column_name: &'static str,
        mappings: Vec<(i64, &'static str)>,
        default_value: &'static str,
    ) -> Self {
        self.add(Transformation::IntToString(IntToStringMapping::new(
            column_name,
            mappings,
            default_value,
        )))
    }

    /// Add a timestamp transformation
    pub fn add_timestamp(self, column_name: &'static str) -> Self {
        self.add(Transformation::Timestamp(TimestampTransformation::new(
            column_name,
        )))
    }

    /// Apply all transformations in the pipeline to a RecordBatch
    pub fn apply(&self, batch: RecordBatch) -> Result<RecordBatch> {
        let mut result = batch;
        for transformation in &self.transformations {
            if transformation.applies_to(&result) {
                result = transformation.apply(result)?;
            }
        }
        Ok(result)
    }
}

pub fn build_pipeline_for_columns(columns: &[ColumnDefinition]) -> Option<TransformationPipeline> {
    let mut pipeline = TransformationPipeline::new();
    let mut has_transformations = false;

    for column in columns {
        if let Some((mapping, default_value)) = column.enum_mapping() {
            let variants = mapping.to_vec();
            pipeline = pipeline.add_int_to_string(column.name, variants, default_value);
            has_transformations = true;
        }

        if column.should_convert_timestamp() {
            pipeline = pipeline.add_timestamp(column.name);
            has_transformations = true;
        }
    }

    if has_transformations {
        Some(pipeline)
    } else {
        None
    }
}

pub fn build_node_pipeline(table: &NodeTable) -> Option<TransformationPipeline> {
    build_pipeline_for_columns(table.columns)
}

pub fn build_relationship_pipeline(table: &RelationshipTable) -> Option<TransformationPipeline> {
    build_pipeline_for_columns(table.columns)
}

pub fn apply_pipeline(
    batch: RecordBatch,
    pipeline: Option<&TransformationPipeline>,
) -> Result<RecordBatch> {
    if let Some(pipeline) = pipeline {
        pipeline.apply(batch)
    } else {
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deltalake::arrow::array::{Int64Array, StringArray};
    use deltalake::arrow::datatypes::{DataType, Field, Schema};
    use deltalake::arrow::record_batch::RecordBatch;
    use std::sync::Arc;

    #[test]
    fn transforms_visibility_level_to_strings() {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("visibility_level", DataType::Int64, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(vec![1, 2, 3, 4])),
                Arc::new(Int64Array::from(vec![Some(0), Some(10), Some(20), None])),
            ],
        )
        .unwrap();

        let mapping = IntToStringMapping::new(
            "visibility_level",
            vec![(0, "private"), (10, "internal"), (20, "public")],
            "unknown",
        );
        let transformed = mapping.apply(batch).unwrap();

        let visibility_col = transformed
            .column(1)
            .as_any()
            .downcast_ref::<StringArray>()
            .unwrap();

        assert_eq!(visibility_col.value(0), "private");
        assert_eq!(visibility_col.value(1), "internal");
        assert_eq!(visibility_col.value(2), "public");
        assert!(visibility_col.is_null(3));
    }

    #[test]
    fn transforms_timestamps_to_timestamp_array() {
        let schema = Arc::new(Schema::new(vec![
            Field::new("id", DataType::Int64, false),
            Field::new("created_at", DataType::Utf8, true),
        ]));

        let batch = RecordBatch::try_new(
            schema,
            vec![
                Arc::new(Int64Array::from(vec![1, 2])),
                Arc::new(StringArray::from(vec![Some("1758217776_178863000"), None])),
            ],
        )
        .unwrap();

        let transformation = TimestampTransformation::new("created_at");
        let transformed = transformation.apply(batch).unwrap();

        let created_col = transformed
            .column(1)
            .as_any()
            .downcast_ref::<TimestampMicrosecondArray>()
            .unwrap();

        assert_eq!(created_col.value(0), 1_758_217_776_178_863);
        assert!(created_col.is_null(1));
    }
}
