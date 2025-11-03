use std::collections::HashMap;

use anyhow::{bail, Context, Result};

use crate::namespace_graph::{
    data_model::{NAMESPACE_NODE_TABLES, NAMESPACE_RELATIONSHIP_TABLES},
    tools::schema::{NodeLabel, RelationshipType},
};
use database::schema::types::{NodeTable, RelationshipTable};

#[derive(Debug, Clone)]
pub struct NodeSchemaInfo {
    pub label: NodeLabel,
    pub table: &'static NodeTable,
    pub primary_key: &'static str,
}

#[derive(Debug, Clone)]
pub struct RelationshipSchemaInfo {
    pub from_label: NodeLabel,
    pub to_label: NodeLabel,
    pub table_name: String,
    pub additional_filters: Vec<RelationshipFilter>,
}

#[derive(Debug, Clone)]
pub struct RelationshipFilter {
    pub column: String,
    pub value: FilterValue,
}

#[derive(Debug, Clone)]
pub enum FilterValue {
    String(String),
}

pub fn lookup_node(label: &NodeLabel) -> Result<NodeSchemaInfo> {
    let table_name = label.as_str();
    let table = NAMESPACE_NODE_TABLES
        .iter()
        .find(|table| table.name == table_name)
        .context(format!("Node table not found for label {}", table_name))?;

    let primary_key = table
        .columns
        .iter()
        .find(|column| column.is_primary_key)
        .map(|column| column.name)
        .context(format!(
            "Primary key not defined for node table {}",
            table_name
        ))?;

    Ok(NodeSchemaInfo {
        label: label.clone(),
        table,
        primary_key,
    })
}

pub fn lookup_relationship(
    rel_type: &RelationshipType,
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<Vec<RelationshipSchemaInfo>> {
    match rel_type {
        RelationshipType::Single(name) => {
            let info = resolve_single_relationship(name, from_label, to_label)?;
            Ok(vec![info])
        }
        RelationshipType::Multiple(names) => {
            let mut infos = Vec::with_capacity(names.len());
            for name in names {
                let info = resolve_single_relationship(name, from_label, to_label)?;
                infos.push(info);
            }
            Ok(infos)
        }
        RelationshipType::Wildcard => resolve_wildcard_relationships(from_label, to_label),
    }
}

fn resolve_single_relationship(
    name: &str,
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<RelationshipSchemaInfo> {
    if let Some(mapped) = resolve_pseudo_relationship(name, from_label, to_label)? {
        return Ok(mapped);
    }

    if let Some(table) = NAMESPACE_RELATIONSHIP_TABLES
        .iter()
        .find(|table| table.name.eq_ignore_ascii_case(name))
    {
        let (from_label, to_label) = select_rel_pair(table, from_label, to_label)?;
        let table_name = compute_physical_table_name(table.name, &from_label, &to_label);
        return Ok(RelationshipSchemaInfo {
            from_label,
            to_label,
            table_name,
            additional_filters: Vec::new(),
        });
    }

    for table in NAMESPACE_RELATIONSHIP_TABLES {
        for (from_table, to_table) in table.from_to_pairs {
            let from_lbl = NodeLabel::from_str(from_table.name).context(format!(
                "Unable to resolve node label for relationship {} from table {}",
                table.name, from_table.name
            ))?;
            let to_lbl = NodeLabel::from_str(to_table.name).context(format!(
                "Unable to resolve node label for relationship {} to table {}",
                table.name, to_table.name
            ))?;
            let physical_name = compute_physical_table_name(table.name, &from_lbl, &to_lbl);
            if physical_name.eq_ignore_ascii_case(name) {
                return Ok(RelationshipSchemaInfo {
                    from_label: from_lbl,
                    to_label: to_lbl,
                    table_name: physical_name,
                    additional_filters: Vec::new(),
                });
            }
        }
    }

    bail!("Relationship table not found for type {}", name);
}

fn resolve_wildcard_relationships(
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<Vec<RelationshipSchemaInfo>> {
    let mut matches = Vec::new();
    for table in NAMESPACE_RELATIONSHIP_TABLES {
        for (from_table, to_table) in table.from_to_pairs {
            let table_from = NodeLabel::from_str(from_table.name).context(format!(
                "Unable to resolve node label for relationship {} from table {}",
                table.name, from_table.name
            ))?;
            let table_to = NodeLabel::from_str(to_table.name).context(format!(
                "Unable to resolve node label for relationship {} to table {}",
                table.name, to_table.name
            ))?;

            let from_matches = from_label.map_or(true, |expected| expected == &table_from);
            let to_matches = to_label.map_or(true, |expected| expected == &table_to);

            if from_matches && to_matches {
                matches.push(RelationshipSchemaInfo {
                    from_label: table_from.clone(),
                    to_label: table_to.clone(),
                    table_name: compute_physical_table_name(table.name, &table_from, &table_to),
                    additional_filters: Vec::new(),
                });
            }
        }
    }

    if matches.is_empty() {
        bail!(
            "No relationship tables found for wildcard between {:?} and {:?}",
            from_label,
            to_label
        );
    }

    Ok(matches)
}

fn select_rel_pair(
    table: &'static RelationshipTable,
    requested_from: Option<&NodeLabel>,
    requested_to: Option<&NodeLabel>,
) -> Result<(NodeLabel, NodeLabel)> {
    let mut pairs = Vec::new();
    for (from_table, to_table) in table.from_to_pairs {
        let from_label = NodeLabel::from_str(from_table.name).context(format!(
            "Unable to resolve node label for relationship {} from table {}",
            table.name, from_table.name
        ))?;
        let to_label = NodeLabel::from_str(to_table.name).context(format!(
            "Unable to resolve node label for relationship {} to table {}",
            table.name, to_table.name
        ))?;
        pairs.push((from_label, to_label));
    }

    if pairs.is_empty() {
        bail!("Relationship {} has no from/to pairs defined", table.name);
    }

    if pairs.len() == 1 {
        return Ok(pairs[0].clone());
    }

    if let (Some(req_from), Some(req_to)) = (requested_from, requested_to) {
        if let Some(pair) = pairs
            .iter()
            .find(|(from_label, to_label)| from_label == req_from && to_label == req_to)
        {
            return Ok(pair.clone());
        }
        if let Some(pair) = pairs
            .iter()
            .find(|(from_label, to_label)| from_label == req_to && to_label == req_from)
        {
            return Ok(pair.clone());
        }
    }

    if let Some(req_from) = requested_from {
        let mut matches: Vec<_> = pairs
            .iter()
            .filter(|(from_label, _)| from_label == req_from)
            .cloned()
            .collect();
        if matches.len() == 1 {
            return Ok(matches.remove(0));
        }
    }

    if let Some(req_to) = requested_to {
        let mut matches: Vec<_> = pairs
            .iter()
            .filter(|(_, to_label)| to_label == req_to)
            .cloned()
            .collect();
        if matches.len() == 1 {
            return Ok(matches.remove(0));
        }
    }

    Ok(pairs[0].clone())
}

fn compute_physical_table_name(
    base_name: &str,
    from_label: &NodeLabel,
    to_label: &NodeLabel,
) -> String {
    match base_name {
        "HAS_DESCRIPTION" => format!("{}_{}", base_name, label_slug(from_label)),
        "NOTE_ON" | "AUTHORED" => format!("{}_{}", base_name, label_slug(to_label)),
        _ => base_name.to_string(),
    }
}

fn label_slug(label: &NodeLabel) -> &'static str {
    match label {
        NodeLabel::Group => "GROUP",
        NodeLabel::Project => "PROJECT",
        NodeLabel::Branch => "BRANCH",
        NodeLabel::User => "USER",
        NodeLabel::Issue => "ISSUE",
        NodeLabel::IssueDescription => "ISSUE_DESCRIPTION",
        NodeLabel::IssueNote => "ISSUE_NOTE",
        NodeLabel::MergeRequest => "MR",
        NodeLabel::MrDescription => "MR_DESCRIPTION",
        NodeLabel::MrNote => "MR_NOTE",
        NodeLabel::Epic => "EPIC",
        NodeLabel::EpicDescription => "EPIC_DESCRIPTION",
        NodeLabel::CiPipeline => "CI_PIPELINE",
        NodeLabel::CiStage => "CI_STAGE",
        NodeLabel::CiJob => "CI_JOB",
        NodeLabel::CiPipelineVariable => "CI_PIPELINE_VARIABLE",
        NodeLabel::CiRunner => "CI_RUNNER",
        NodeLabel::CiRunnerMachine => "CI_RUNNER_MACHINE",
        NodeLabel::Vulnerability => "VULNERABILITY",
        NodeLabel::VulnerabilityFinding => "VULNERABILITY_FINDING",
        NodeLabel::VulnerabilityScanner => "VULNERABILITY_SCANNER",
        NodeLabel::VulnerabilityIdentifier => "VULNERABILITY_IDENTIFIER",
        NodeLabel::VulnerabilityFeedback => "VULNERABILITY_FEEDBACK",
    }
}

fn resolve_pseudo_relationship(
    name: &str,
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<Option<RelationshipSchemaInfo>> {
    let normalized = name.to_ascii_uppercase();
    match normalized.as_str() {
        "BELONGS_TO" => map_belongs_to(from_label, to_label),
        "BLOCKS" => map_issue_link("blocks", from_label, to_label),
        "RELATES_TO" => map_issue_link("relates_to", from_label, to_label),
        _ => Ok(None),
    }
}

fn map_belongs_to(
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<Option<RelationshipSchemaInfo>> {
    let from = from_label.context("BELONGS_TO relationship requires from node label")?;
    let to = to_label.context("BELONGS_TO relationship requires to node label")?;

    let mut alias_map: HashMap<(NodeLabel, NodeLabel), &str> = HashMap::new();
    alias_map.insert((NodeLabel::Issue, NodeLabel::Project), "ISSUE_IN_PROJECT");
    alias_map.insert((NodeLabel::Project, NodeLabel::Group), "PROJECT_TO_GROUP");
    alias_map.insert(
        (NodeLabel::MergeRequest, NodeLabel::Project),
        "MR_TO_PROJECT",
    );

    if let Some(name) = alias_map.get(&(from.clone(), to.clone())) {
        let table = NAMESPACE_RELATIONSHIP_TABLES
            .iter()
            .find(|table| table.name.eq_ignore_ascii_case(name))
            .context(format!("Relationship table not found for alias {}", name))?;

        let table_name = compute_physical_table_name(table.name, from, to);
        return Ok(Some(RelationshipSchemaInfo {
            from_label: from.clone(),
            to_label: to.clone(),
            table_name,
            additional_filters: Vec::new(),
        }));
    }

    // Try reverse direction for incoming traversals
    if let Some(name) = alias_map.get(&(to.clone(), from.clone())) {
        let table = NAMESPACE_RELATIONSHIP_TABLES
            .iter()
            .find(|table| table.name.eq_ignore_ascii_case(name))
            .context(format!("Relationship table not found for alias {}", name))?;

        let table_name = compute_physical_table_name(table.name, to, from);
        return Ok(Some(RelationshipSchemaInfo {
            from_label: to.clone(),
            to_label: from.clone(),
            table_name,
            additional_filters: Vec::new(),
        }));
    }

    bail!(
        "Unable to resolve BELONGS_TO relationship between {:?} and {:?}",
        from_label,
        to_label
    );
}

fn map_issue_link(
    link_type: &str,
    from_label: Option<&NodeLabel>,
    to_label: Option<&NodeLabel>,
) -> Result<Option<RelationshipSchemaInfo>> {
    let from = from_label.context("Issue link relationship requires from node label")?;
    let to = to_label.context("Issue link relationship requires to node label")?;

    if *from != NodeLabel::Issue || *to != NodeLabel::Issue {
        bail!(
            "Issue link relationship applies only to Issue nodes (got {:?} -> {:?})",
            from,
            to
        );
    }

    let table = NAMESPACE_RELATIONSHIP_TABLES
        .iter()
        .find(|table| table.name.eq_ignore_ascii_case("LINKED_TO"))
        .context("LINKED_TO relationship table not found")?;

    let table_name = compute_physical_table_name(table.name, from, to);

    Ok(Some(RelationshipSchemaInfo {
        from_label: from.clone(),
        to_label: to.clone(),
        table_name,
        additional_filters: vec![RelationshipFilter {
            column: "link_type".to_string(),
            value: FilterValue::String(link_type.to_string()),
        }],
    }))
}
