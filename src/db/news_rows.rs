//! Diesel transfer objects for news hierarchy queries and explicit imports.
//! Converting a row into a domain value intentionally drops storage metadata.

use chrono::NaiveDateTime;
use diesel::prelude::*;
use serde::{Deserialize, Serialize};

use crate::models::{Bundle, Category, NewBundle, NewCategory};

/// Represents a news category in the database.
#[derive(Queryable, Serialize, Deserialize, Debug)]
pub struct CategoryRow {
    /// Unique category identifier.
    pub id: i32,
    /// Parent bundle identifier, if any.
    pub bundle_id: Option<i32>,
    /// Category name.
    pub name: String,
    /// Category GUID.
    pub guid: Option<String>,
    /// Add serial number metadata.
    pub add_sn: Option<i32>,
    /// Delete serial number metadata.
    pub delete_sn: Option<i32>,
    /// Creation timestamp.
    pub created_at: Option<NaiveDateTime>,
}

/// Parameters for creating a new news category.
#[derive(Insertable, Deserialize)]
#[diesel(table_name = crate::schema::news_categories)]
pub struct NewCategoryRow<'a> {
    /// Category name.
    pub name: &'a str,
    /// Parent bundle identifier, if any.
    pub bundle_id: Option<i32>,
    /// Category GUID.
    pub guid: Option<String>,
    /// Add serial number metadata.
    pub add_sn: Option<i32>,
    /// Delete serial number metadata.
    pub delete_sn: Option<i32>,
    /// Creation timestamp.
    pub created_at: Option<NaiveDateTime>,
}

/// Represents a news bundle (grouping of categories) in the database.
#[derive(Queryable, Serialize, Deserialize, Debug)]
pub struct BundleRow {
    /// Unique bundle identifier.
    pub id: i32,
    /// Parent bundle identifier for nested bundles.
    pub parent_bundle_id: Option<i32>,
    /// Bundle name.
    pub name: String,
    /// Bundle GUID.
    pub guid: Option<String>,
    /// Creation timestamp.
    pub created_at: Option<NaiveDateTime>,
}

/// Parameters for creating a new news bundle.
#[derive(Insertable, Deserialize)]
#[diesel(table_name = crate::schema::news_bundles)]
pub struct NewBundleRow<'a> {
    /// Parent bundle identifier for nested bundles.
    pub parent_bundle_id: Option<i32>,
    /// Bundle name.
    pub name: &'a str,
    /// Bundle GUID.
    pub guid: Option<String>,
    /// Creation timestamp.
    pub created_at: Option<NaiveDateTime>,
}

impl From<CategoryRow> for Category {
    fn from(row: CategoryRow) -> Self {
        Self {
            id: row.id,
            bundle_id: row.bundle_id,
            name: row.name,
        }
    }
}

impl From<BundleRow> for Bundle {
    fn from(row: BundleRow) -> Self {
        Self {
            id: row.id,
            parent_bundle_id: row.parent_bundle_id,
            name: row.name,
        }
    }
}

impl<'a> From<&NewCategory<'a>> for NewCategoryRow<'a> {
    fn from(category: &NewCategory<'a>) -> Self {
        Self {
            name: category.name,
            bundle_id: category.bundle_id,
            guid: None,
            add_sn: None,
            delete_sn: None,
            created_at: None,
        }
    }
}

impl<'a> From<&NewBundle<'a>> for NewBundleRow<'a> {
    fn from(bundle: &NewBundle<'a>) -> Self {
        Self {
            name: bundle.name,
            parent_bundle_id: bundle.parent_bundle_id,
            guid: None,
            created_at: None,
        }
    }
}
