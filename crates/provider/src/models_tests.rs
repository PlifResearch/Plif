use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

async fn server_answering(status: u16, body: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/models"))
        .and(header("authorization", "Bearer sk-test"))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn an_accepted_key_lists_the_models() {
    let server = server_answering(
        200,
        r#"{"object":"list","data":[{"id":"deepseek-v4-pro"},{"id":"deepseek-flash"}]}"#,
    )
    .await;

    let check = check_key(&format!("{}/", server.uri()), "sk-test")
        .await
        .unwrap();

    assert_eq!(
        check,
        KeyCheck::Accepted(vec![
            "deepseek-flash".to_owned(),
            "deepseek-v4-pro".to_owned()
        ])
    );
}

#[tokio::test]
async fn a_rejected_key_is_an_error() {
    let server = server_answering(401, r#"{"error":{"message":"Authentication Fails"}}"#).await;

    let error = check_key(&server.uri(), "sk-test").await.unwrap_err();

    assert!(
        matches!(error, ProviderError::Unauthorized(message) if message == "Authentication Fails")
    );
}

#[tokio::test]
async fn endpoints_without_a_model_list_leave_the_key_unverified() {
    let server = server_answering(404, "not found").await;

    let check = check_key(&server.uri(), "sk-test").await.unwrap();

    assert!(matches!(check, KeyCheck::Unverified(reason) if reason.contains("HTTP 404")));
}

#[tokio::test]
async fn unreachable_hosts_are_reported() {
    let error = check_key("http://127.0.0.1:9", "sk-test")
        .await
        .unwrap_err();

    assert!(matches!(error, ProviderError::Unreachable(_)), "{error:?}");
}
