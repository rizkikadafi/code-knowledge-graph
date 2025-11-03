use std::collections::HashSet;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinType {
    #[allow(dead_code)]
    Inner,
    #[allow(dead_code)]
    Left,
    Cross,
}

#[derive(Debug, Clone)]
pub struct SqlBuilder {
    select: Vec<String>,
    from: Option<String>,
    joins: Vec<(JoinType, String, Option<String>)>,
    where_clauses: Vec<String>,
    group_by: Vec<String>,
    order_by: Vec<String>,
    limit: Option<u32>,
    distinct: bool,
    joined_aliases: HashSet<String>,
}

impl SqlBuilder {
    pub fn new() -> Self {
        Self {
            select: Vec::new(),
            from: None,
            joins: Vec::new(),
            where_clauses: Vec::new(),
            group_by: Vec::new(),
            order_by: Vec::new(),
            limit: None,
            distinct: false,
            joined_aliases: HashSet::new(),
        }
    }

    #[allow(dead_code)]
    pub fn select(&mut self, expr: impl Into<String>) {
        self.select.push(expr.into());
    }

    pub fn set_select(&mut self, items: Vec<String>) {
        self.select = items;
    }

    #[allow(dead_code)]
    pub fn set_distinct(&mut self, distinct: bool) {
        self.distinct = distinct;
    }

    pub fn set_from(&mut self, from: impl Into<String>) {
        self.from = Some(from.into());
    }

    pub fn add_join(&mut self, join_type: JoinType, table: impl Into<String>, on: Option<String>) {
        self.joins.push((
            join_type,
            table.into(),
            on.map(|expr| expr.trim().to_string()),
        ));
    }

    pub fn add_where(&mut self, condition: impl Into<String>) {
        let cond = condition.into().trim().to_string();
        if !cond.is_empty() {
            self.where_clauses.push(cond);
        }
    }

    pub fn add_group_by(&mut self, expr: impl Into<String>) {
        let expr = expr.into().trim().to_string();
        if !expr.is_empty() {
            self.group_by.push(expr);
        }
    }

    #[allow(dead_code)]
    pub fn set_group_by(&mut self, exprs: Vec<String>) {
        self.group_by = exprs;
    }

    pub fn add_order_by(&mut self, expr: impl Into<String>) {
        let expr = expr.into().trim().to_string();
        if !expr.is_empty() {
            self.order_by.push(expr);
        }
    }

    pub fn set_limit(&mut self, limit: Option<u32>) {
        self.limit = limit;
    }

    pub fn is_from_set(&self) -> bool {
        self.from.is_some()
    }

    pub fn has_alias(&self, alias: &str) -> bool {
        self.joined_aliases.contains(alias)
    }

    pub fn record_alias(&mut self, alias: impl Into<String>) {
        self.joined_aliases.insert(alias.into());
    }

    pub fn build(&self) -> String {
        let mut sql = String::new();

        let select_clause = if self.select.is_empty() {
            "SELECT *".to_string()
        } else {
            let mut clause = String::from("SELECT ");
            if self.distinct {
                clause.push_str("DISTINCT ");
            }
            clause.push_str(&self.select.join(", "));
            clause
        };
        writeln!(&mut sql, "{}", select_clause).unwrap();

        if let Some(from) = &self.from {
            writeln!(&mut sql, "FROM {}", from).unwrap();
        }

        for (join_type, table, on_clause) in &self.joins {
            match join_type {
                JoinType::Inner => {
                    if let Some(on) = on_clause {
                        writeln!(&mut sql, "INNER JOIN {} ON {}", table, on).unwrap();
                    } else {
                        writeln!(&mut sql, "INNER JOIN {}", table).unwrap();
                    }
                }
                JoinType::Left => {
                    if let Some(on) = on_clause {
                        writeln!(&mut sql, "LEFT JOIN {} ON {}", table, on).unwrap();
                    } else {
                        writeln!(&mut sql, "LEFT JOIN {}", table).unwrap();
                    }
                }
                JoinType::Cross => {
                    writeln!(&mut sql, "CROSS JOIN {}", table).unwrap();
                }
            }
        }

        if !self.where_clauses.is_empty() {
            writeln!(&mut sql, "WHERE {}", self.where_clauses.join("\n  AND ")).unwrap();
        }

        if !self.group_by.is_empty() {
            writeln!(&mut sql, "GROUP BY {}", self.group_by.join(", ")).unwrap();
        }

        if !self.order_by.is_empty() {
            writeln!(&mut sql, "ORDER BY {}", self.order_by.join(", ")).unwrap();
        }

        if let Some(limit) = self.limit {
            writeln!(&mut sql, "LIMIT {}", limit).unwrap();
        }

        sql.trim_end().to_string()
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct UnionQueryBuilder {
    branches: Vec<SqlBuilder>,
    order_by: Vec<String>,
    limit: Option<u32>,
    distinct: bool,
    joined_aliases: HashSet<String>,
}

#[allow(dead_code)]
impl UnionQueryBuilder {
    pub fn new() -> Self {
        Self {
            branches: Vec::new(),
            order_by: Vec::new(),
            limit: None,
            distinct: false,
            joined_aliases: HashSet::new(),
        }
    }

    pub fn push_branch(&mut self, builder: SqlBuilder) {
        self.branches.push(builder);
    }

    #[allow(dead_code)]
    pub fn set_distinct(&mut self, distinct: bool) {
        self.distinct = distinct;
    }

    pub fn set_limit(&mut self, limit: Option<u32>) {
        self.limit = limit;
    }

    pub fn add_order_by(&mut self, expr: impl Into<String>) {
        let expr = expr.into().trim().to_string();
        if !expr.is_empty() {
            self.order_by.push(expr);
        }
    }

    pub fn build(&self) -> String {
        assert!(
            !self.branches.is_empty(),
            "UnionQueryBuilder must contain at least one branch"
        );
        let union_keyword = if self.distinct { "UNION" } else { "UNION ALL" };

        let mut sql = self
            .branches
            .iter()
            .map(|builder| format!("({})", builder.build()))
            .collect::<Vec<_>>()
            .join(&format!("\n{}\n", union_keyword));

        if !self.order_by.is_empty() {
            sql.push_str(&format!("\nORDER BY {}", self.order_by.join(", ")));
        }

        if let Some(limit) = self.limit {
            sql.push_str(&format!("\nLIMIT {}", limit));
        }

        sql
    }
}
