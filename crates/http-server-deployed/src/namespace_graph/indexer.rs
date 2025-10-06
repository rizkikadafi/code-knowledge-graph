use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use deltalake::datafusion::prelude::SessionContext;

use crate::namespace_graph::NamespaceHierarchyEntry;

use super::NamespaceHierarchyCache;

pub struct NamespaceIndexer {
    delta_root: PathBuf,
    session: Arc<SessionContext>,
    hierarchy: NamespaceHierarchyCache,
}

impl NamespaceIndexer {
    pub async fn new(delta_root: impl AsRef<Path>) -> Result<Self> {
        let delta_root = delta_root.as_ref().to_path_buf();
        let session = Arc::new(SessionContext::new());
        let hierarchy = NamespaceHierarchyCache::load(&delta_root).await?;

        Ok(Self {
            delta_root,
            session,
            hierarchy,
        })
    }

    pub fn delta_root(&self) -> &Path {
        &self.delta_root
    }

    pub fn session(&self) -> Arc<SessionContext> {
        Arc::clone(&self.session)
    }

    pub fn hierarchy(&self) -> &NamespaceHierarchyCache {
        &self.hierarchy
    }

    pub fn root_namespace_ids(&self) -> &[i64] {
        self.hierarchy.root_ids()
    }

    pub fn hierarchy_entry(&self, namespace_id: i64) -> Option<&NamespaceHierarchyEntry> {
        self.hierarchy.get(namespace_id)
    }

    pub fn traversal_path(&self, namespace_id: i64) -> Option<Arc<[i64]>> {
        self.hierarchy
            .get(namespace_id)
            .map(|entry| Arc::from(entry.traversal_path().to_vec()))
    }

    pub fn root_namespace_id(&self, namespace_id: i64) -> Option<i64> {
        self.hierarchy
            .get(namespace_id)
            .map(|entry| entry.root_id())
    }

    pub async fn refresh_hierarchy(&mut self) -> Result<()> {
        self.hierarchy = NamespaceHierarchyCache::load(&self.delta_root).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn initializes_with_hierarchy() {
        let temp_dir = tempfile::tempdir().expect("temp dir");
        let delta_root = temp_dir.path();

        // The cache load will fail because the namespaces table is missing.
        // We just assert that the error propagates so callers can decide how to handle it.
        let result = NamespaceIndexer::new(delta_root).await;
        assert!(result.is_err());
    }
}
