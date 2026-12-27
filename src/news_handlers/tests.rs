//! Unit tests for news handler helpers.

use rstest::fixture;

use super::*;

/// Returns a `PostArticleRequest` with sensible default values for testing.
#[fixture]
fn default_post_article_request() -> PostArticleRequest {
    PostArticleRequest {
        path: "/news".to_string(),
        title: "Test Article".to_string(),
        flags: 0,
        data_flavor: "text/plain".to_string(),
        data: "Test content".to_string(),
    }
}

#[test]
fn post_article_request_to_db_params_maps_title() {
    let req = PostArticleRequest {
        title: "Hello World".to_string(),
        ..default_post_article_request()
    };
    let params = req.to_db_params();
    assert_eq!(
        params.title, "Hello World",
        "post article request to db params maps title: params.title"
    );
}

#[test]
fn post_article_request_to_db_params_maps_flags() {
    let req = PostArticleRequest {
        flags: 42,
        ..default_post_article_request()
    };
    let params = req.to_db_params();
    assert_eq!(
        params.flags, 42,
        "post article request to db params maps flags: params.flags"
    );
}

#[test]
fn post_article_request_to_db_params_maps_data_flavour() {
    let req = PostArticleRequest {
        data_flavor: "text/html".to_string(),
        ..default_post_article_request()
    };
    let params = req.to_db_params();
    assert_eq!(
        params.data_flavor, "text/html",
        "post article request to db params maps data flavour: params.data_flavor"
    );
}

#[test]
fn post_article_request_to_db_params_maps_data() {
    let req = PostArticleRequest {
        data: "Article body content".to_string(),
        ..default_post_article_request()
    };
    let params = req.to_db_params();
    assert_eq!(
        params.data, "Article body content",
        "post article request to db params maps data: params.data"
    );
}

#[test]
fn post_article_request_to_db_params_excludes_path() {
    let req = PostArticleRequest {
        path: "/news/category".to_string(),
        ..default_post_article_request()
    };
    let params = req.to_db_params();
    // Path is not part of CreateRootArticleParams; it's used separately
    // for the path lookup. Verify the other fields are correctly mapped.
    assert_eq!(
        params.title, "Test Article",
        "post article request to db params excludes path: params.title"
    );
    assert_eq!(
        params.flags, 0,
        "post article request to db params excludes path: params.flags"
    );
    assert_eq!(
        params.data_flavor, "text/plain",
        "post article request to db params excludes path: params.data_flavor"
    );
    assert_eq!(
        params.data, "Test content",
        "post article request to db params excludes path: params.data"
    );
}
