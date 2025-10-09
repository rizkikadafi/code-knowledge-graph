//! Shared macro helpers for declarative schema definitions.

macro_rules! kg_attr_nullable {
    (nullable $(, $rest:ident)*) => { true };
    ($first:ident $(, $rest:ident)*) => { kg_attr_nullable!($($rest),*) };
    () => { false };
}

macro_rules! kg_attr_primary_key {
    (primary_key $(, $rest:ident)*) => { true };
    ($first:ident $(, $rest:ident)*) => { kg_attr_primary_key!($($rest),*) };
    () => { false };
}

macro_rules! kg_apply_nullable {
    ($col:expr, $($attr:ident),*) => {{
        if kg_attr_nullable!($($attr),*) { $col.nullable() } else { $col }
    }};
}

macro_rules! kg_apply_primary_key {
    ($col:expr, $($attr:ident),*) => {{
        if kg_attr_primary_key!($($attr),*) { $col.primary_key() } else { $col }
    }};
}

macro_rules! kg_column_definition {
    ($name:literal, string $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name).string();
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
    ($name:literal, int32 $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name).int32();
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
    ($name:literal, int64 $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name).int64();
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
    ($name:literal, uint8 $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name).uint8();
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
    ($name:literal, uint32 $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name).uint32();
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
    ($name:literal, default $(, $attr:ident)*) => {{
        let col = ColumnDefinition::new($name);
        let col = kg_apply_nullable!(col, $($attr),*);
        kg_apply_primary_key!(col, $($attr),*)
    }};
}

macro_rules! kg_columns_array {
    ( $( ($name:literal, $ty:ident $(, $attr:ident)*) ),* $(,)? ) => {
        &[
            $( kg_column_definition!($name, $ty $(, $attr)*) ),*
        ]
    };
}
