use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

use anyhow::{bail, Context, Result};
use deltalake::arrow::array::{
    Array, Int64Array, LargeListArray, LargeStringArray, ListArray, StringArray,
};
use deltalake::arrow::datatypes::DataType;
use deltalake::datafusion::prelude::*;
use deltalake::DeltaTableBuilder;
use tracing::warn;

const NAMESPACES_TABLE_NAME: &str = "namespaces";

#[derive(Debug, Clone)]
pub struct NamespaceHierarchyEntry {
    id: i64,
    parent_id: Option<i64>,
    root_id: i64,
    traversal_path: Arc<[i64]>,
    depth: usize,
    name: Option<String>,
    path: Option<String>,
}

impl NamespaceHierarchyEntry {
    pub fn id(&self) -> i64 {
        self.id
    }

    pub fn parent_id(&self) -> Option<i64> {
        self.parent_id
    }

    pub fn root_id(&self) -> i64 {
        self.root_id
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    pub fn is_root(&self) -> bool {
        self.id == self.root_id
    }

    pub fn traversal_path(&self) -> &[i64] {
        &self.traversal_path
    }

    pub fn ancestors(&self) -> &[i64] {
        let len = self.traversal_path.len();
        &self.traversal_path[..len.saturating_sub(1)]
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }
}

#[derive(Debug, Clone)]
pub struct NamespaceHierarchyCache {
    entries: HashMap<i64, NamespaceHierarchyEntry>,
    children: HashMap<i64, Vec<i64>>,
    roots: Vec<i64>,
}

impl NamespaceHierarchyCache {
    pub async fn load(delta_root: impl AsRef<Path>) -> Result<Self> {
        let namespaces_path = delta_root.as_ref().join(NAMESPACES_TABLE_NAME);
        let table_uri = namespaces_path
            .to_str()
            .context("namespaces Delta table path contains invalid UTF-8")?;

        let table = DeltaTableBuilder::from_uri(table_uri)
            .load()
            .await
            .context(
            "Failed to load namespaces Delta table. Ensure the ingestion pipeline has created it.",
        )?;

        let table = Arc::new(table);
        let ctx = SessionContext::new();
        ctx.register_table(NAMESPACES_TABLE_NAME, table.clone())?;

        let df = ctx.table(NAMESPACES_TABLE_NAME).await?.select(vec![
            col("id"),
            col("parent_id"),
            col("traversal_ids"),
            col("name"),
            col("path"),
        ])?;

        let traversal_field = df
            .schema()
            .field_with_unqualified_name("traversal_ids")
            .context("namespaces.traversal_ids column missing from Delta schema")?;

        match traversal_field.data_type() {
            DataType::List(_) | DataType::LargeList(_) => {}
            other => {
                warn!(
                    ?other,
                    "namespaces.traversal_ids column has unexpected type; expected INT64 list"
                );
                bail!("namespaces.traversal_ids column is not an INT64 list (found {other:?})");
            }
        }

        let batches = df.collect().await?;
        let mut entries = Vec::new();

        for batch in batches {
            let ids = batch
                .column(0)
                .as_any()
                .downcast_ref::<Int64Array>()
                .context("namespaces.id column must be Int64")?;
            let parents = batch
                .column(1)
                .as_any()
                .downcast_ref::<Int64Array>()
                .context("namespaces.parent_id column must be Int64")?;
            let traversal = batch.column(2).clone();
            let names = batch.column(3).clone();
            let paths = batch.column(4).clone();

            for row in 0..batch.num_rows() {
                let id = ids.value(row);
                let parent_id = if parents.is_null(row) {
                    None
                } else {
                    Some(parents.value(row))
                };

                let traversal_ids = extract_int64_list(traversal.as_ref(), row).with_context(|| {
                    format!("namespace {id} is missing traversal_ids; ensure CDC includes this column")
                })?;

                if traversal_ids.is_empty() {
                    bail!("namespace {id} has empty traversal_ids");
                }

                let root_id = *traversal_ids
                    .first()
                    .expect("checked traversal_ids is not empty");
                let depth = traversal_ids.len() - 1;

                let name = string_value(names.as_ref(), row)?;
                let path = string_value(paths.as_ref(), row)?;

                let entry = NamespaceHierarchyEntry {
                    id,
                    parent_id,
                    root_id,
                    traversal_path: traversal_ids,
                    depth,
                    name,
                    path,
                };

                entries.push(entry);
            }
        }

        let mut entries_map = HashMap::with_capacity(entries.len());
        let mut children: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut roots = Vec::new();

        for entry in entries {
            let id = entry.id;
            if entry.is_root() {
                roots.push(id);
            }

            if let Some(parent_id) = entry.parent_id {
                children.entry(parent_id).or_default().push(id);
            }

            entries_map.insert(id, entry);
        }

        for values in children.values_mut() {
            values.sort_unstable();
        }
        roots.sort_unstable();

        Ok(Self {
            entries: entries_map,
            children,
            roots,
        })
    }

    pub fn get(&self, namespace_id: i64) -> Option<&NamespaceHierarchyEntry> {
        self.entries.get(&namespace_id)
    }

    pub fn contains(&self, namespace_id: i64) -> bool {
        self.entries.contains_key(&namespace_id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn root_ids(&self) -> &[i64] {
        &self.roots
    }

    pub fn root_entries(&self) -> impl Iterator<Item = &NamespaceHierarchyEntry> {
        self.roots.iter().filter_map(|id| self.entries.get(id))
    }

    pub fn children_of(&self, namespace_id: i64) -> &[i64] {
        static EMPTY: &[i64] = &[];
        self.children
            .get(&namespace_id)
            .map(|children| children.as_slice())
            .unwrap_or(EMPTY)
    }

    pub fn descendants_of(&self, namespace_id: i64) -> Option<Vec<i64>> {
        self.entries
            .contains_key(&namespace_id)
            .then(|| self.collect_descendants(namespace_id, false))
    }

    pub fn self_and_descendants_of(&self, namespace_id: i64) -> Option<Vec<i64>> {
        self.entries
            .contains_key(&namespace_id)
            .then(|| self.collect_descendants(namespace_id, true))
    }

    pub fn is_descendant(&self, ancestor_id: i64, candidate_id: i64) -> bool {
        self.entries
            .get(&candidate_id)
            .map(|entry| {
                entry
                    .traversal_path()
                    .iter()
                    .any(|&value| value == ancestor_id)
            })
            .unwrap_or(false)
    }

    pub fn iter(&self) -> impl Iterator<Item = &NamespaceHierarchyEntry> {
        self.entries.values()
    }

    fn collect_descendants(&self, start: i64, include_self: bool) -> Vec<i64> {
        let mut result = Vec::new();
        let mut queue = VecDeque::new();

        if include_self {
            result.push(start);
        }

        if let Some(children) = self.children.get(&start) {
            for &child in children {
                queue.push_back(child);
            }
        }

        while let Some(namespace_id) = queue.pop_front() {
            result.push(namespace_id);
            if let Some(children) = self.children.get(&namespace_id) {
                for &child in children {
                    queue.push_back(child);
                }
            }
        }

        result
    }
}

fn extract_int64_list(array: &dyn Array, index: usize) -> Result<Arc<[i64]>> {
    if array.is_null(index) {
        bail!("list column is NULL at row {index}");
    }

    match array.data_type() {
        DataType::List(_) => {
            let list = array
                .as_any()
                .downcast_ref::<ListArray>()
                .context("Expected ListArray for traversal_ids")?;
            let values = list.values();
            let ints = values
                .as_any()
                .downcast_ref::<Int64Array>()
                .context("Expected Int64Array backing traversal_ids")?;

            let offsets = list.value_offsets();
            let start = offsets[index] as usize;
            let end = offsets[index + 1] as usize;
            let mut result = Vec::with_capacity(end - start);
            for i in start..end {
                result.push(ints.value(i));
            }
            Ok(Arc::from(result))
        }
        DataType::LargeList(_) => {
            let list = array
                .as_any()
                .downcast_ref::<LargeListArray>()
                .context("Expected LargeListArray for traversal_ids")?;
            let values = list.values();
            let ints = values
                .as_any()
                .downcast_ref::<Int64Array>()
                .context("Expected Int64Array backing traversal_ids")?;

            let offsets = list.value_offsets();
            let start = offsets[index] as usize;
            let end = offsets[index + 1] as usize;
            let mut result = Vec::with_capacity(end - start);
            for i in start..end {
                result.push(ints.value(i));
            }
            Ok(Arc::from(result))
        }
        other => bail!("Unsupported data type for traversal_ids: {other:?}"),
    }
}

fn string_value(array: &dyn Array, index: usize) -> Result<Option<String>> {
    if array.is_null(index) {
        return Ok(None);
    }

    match array.data_type() {
        DataType::Utf8 => {
            let values = array
                .as_any()
                .downcast_ref::<StringArray>()
                .context("Expected Utf8 StringArray")?;
            Ok(Some(values.value(index).to_string()))
        }
        DataType::LargeUtf8 => {
            let values = array
                .as_any()
                .downcast_ref::<LargeStringArray>()
                .context("Expected LargeUtf8 StringArray")?;
            Ok(Some(values.value(index).to_string()))
        }
        other => bail!("Unsupported string column type {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use deltalake::arrow::array::{ArrayRef, Int64Array, ListArray, StringArray};
    use deltalake::arrow::datatypes::Int64Type;
    use deltalake::arrow::record_batch::RecordBatch;

    fn list_array_from_slices(values: &[&[i64]]) -> ArrayRef {
        let iter = values
            .iter()
            .map(|slice| Some(slice.iter().copied().map(Some)));
        Arc::new(ListArray::from_iter_primitive::<Int64Type, _, _>(iter))
    }

    #[test]
    fn ancestors_slice_excludes_self() {
        let entry = NamespaceHierarchyEntry {
            id: 3,
            parent_id: Some(2),
            root_id: 1,
            traversal_path: Arc::from([1, 2, 3]),
            depth: 2,
            name: None,
            path: None,
        };

        assert_eq!(entry.ancestors(), &[1, 2]);
    }

    #[test]
    fn collect_descendants_returns_depth_first_order() {
        let mut cache = NamespaceHierarchyCache {
            entries: HashMap::new(),
            children: HashMap::new(),
            roots: vec![1],
        };

        cache.children.insert(1, vec![2, 3]);
        cache.children.insert(2, vec![4]);
        cache.children.insert(3, vec![]);
        cache.children.insert(4, vec![]);

        let descendants = cache.collect_descendants(1, true);
        assert_eq!(descendants, vec![1, 2, 3, 4]);

        let descendants_without_self = cache.collect_descendants(1, false);
        assert_eq!(descendants_without_self, vec![2, 3, 4]);
    }

    #[test]
    fn extract_from_record_batch() {
        let batch = RecordBatch::try_from_iter(vec![
            ("id", Arc::new(Int64Array::from(vec![1, 2])) as ArrayRef),
            (
                "parent_id",
                Arc::new(Int64Array::from(vec![0, 1])) as ArrayRef,
            ),
            ("traversal_ids", list_array_from_slices(&[&[1], &[1, 2]])),
            (
                "name",
                Arc::new(StringArray::from(vec!["root", "child"])) as ArrayRef,
            ),
            (
                "path",
                Arc::new(StringArray::from(vec!["/root", "/root/child"])) as ArrayRef,
            ),
        ])
        .expect("record batch");

        let ids = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        let parents = batch
            .column(1)
            .as_any()
            .downcast_ref::<Int64Array>()
            .unwrap();
        let traversal = batch.column(2).clone();
        let names = batch.column(3).clone();
        let paths = batch.column(4).clone();

        let mut entries = Vec::new();
        for row in 0..batch.num_rows() {
            let id = ids.value(row);
            let parent_id = if parents.is_null(row) {
                None
            } else {
                Some(parents.value(row))
            };
            let traversal_ids = extract_int64_list(traversal.as_ref(), row).unwrap();
            let root_id = *traversal_ids.first().unwrap();
            let depth = traversal_ids.len() - 1;
            let name = string_value(names.as_ref(), row).unwrap();
            let path = string_value(paths.as_ref(), row).unwrap();

            entries.push(NamespaceHierarchyEntry {
                id,
                parent_id,
                root_id,
                traversal_path: traversal_ids,
                depth,
                name,
                path,
            });
        }

        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, 1);
        assert!(entries[0].is_root());
        assert_eq!(entries[1].parent_id, Some(1));
        assert_eq!(entries[1].traversal_path(), &[1, 2]);
    }
}
