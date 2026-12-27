//! Encode the ordered metadata and optional body of a news article.

use crate::{field_id::FieldId, models::Article};

/// Push an optional i32 field as big-endian bytes if present.
fn push_optional_i32(params: &mut Vec<(FieldId, Vec<u8>)>, field: FieldId, value: Option<i32>) {
    if let Some(v) = value {
        params.push((field, v.to_be_bytes().to_vec()));
    }
}

/// Push an optional string field as bytes if present.
fn push_optional_str(params: &mut Vec<(FieldId, Vec<u8>)>, field: FieldId, value: Option<&str>) {
    if let Some(s) = value {
        params.push((field, s.as_bytes().to_vec()));
    }
}

/// Encode article metadata and body fields in protocol order.
pub(super) fn article_to_params(article: &Article) -> Vec<(FieldId, Vec<u8>)> {
    let mut params: Vec<(FieldId, Vec<u8>)> = Vec::new();
    params.push((FieldId::NewsTitle, article.title.as_bytes().to_vec()));
    push_optional_str(&mut params, FieldId::NewsPoster, article.poster.as_deref());
    params.push((
        FieldId::NewsDate,
        article
            .posted_at
            .and_utc()
            .timestamp_millis()
            .to_be_bytes()
            .to_vec(),
    ));
    push_optional_i32(&mut params, FieldId::NewsPrevId, article.prev_article_id);
    push_optional_i32(&mut params, FieldId::NewsNextId, article.next_article_id);
    push_optional_i32(
        &mut params,
        FieldId::NewsParentId,
        article.parent_article_id,
    );
    push_optional_i32(
        &mut params,
        FieldId::NewsFirstChildId,
        article.first_child_article_id,
    );
    params.push((
        FieldId::NewsArticleFlags,
        article.flags.to_be_bytes().to_vec(),
    ));
    params.push((
        FieldId::NewsDataFlavor,
        article
            .data_flavor
            .as_deref()
            .unwrap_or("text/plain")
            .as_bytes()
            .to_vec(),
    ));
    push_optional_str(
        &mut params,
        FieldId::NewsArticleData,
        article.data.as_deref(),
    );
    params
}
