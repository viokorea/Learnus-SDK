use super::*;
use crate::{
    ApprovedSession, LearnUsClient,
    mock::{Response as Reply, Server},
    policy::backoff,
};

#[test]
fn codes_remain_identical_across_display_serde_and_client() {
    use Fault::*;
    for code in [
        Auth,
        Expired,
        Forbidden,
        Restricted,
        Missing,
        Unsupported,
        Empty,
        Parse,
        Network,
        Busy,
        Cancelled,
        Paused,
        Limit,
        Partial,
        Timeout,
        Invalid,
        Closed,
        Sink,
    ] {
        assert_eq!(serde_json::to_value(code).unwrap(), code.code());
        assert_eq!(code.to_string(), code.code());
    }
    let approved = ApprovedSession::new(jar())
        .with_storage(|r| r.activity == "42:f:20" && r.attachment.is_none());
    let c = LearnUsClient::builder().session(approved).build().unwrap();
    assert_eq!(format!("{c:?}"), "LearnUsClient(<redacted>)");
    c.close();
    assert_eq!(
        LearnUsClient::builder()
            .session(ApprovedSession::new(jar()))
            .synthetic()
            .err(),
        Some(Invalid)
    );
    let past = "Sun, 06 Nov 1994 08:49:37 GMT";
    assert_eq!(backoff(1, Some(past)), Duration::ZERO);
    let jitter = backoff(0, Some("invalid")).as_millis();
    assert!((500..800).contains(&jitter));
    assert!(backoff(100, None) < Duration::from_secs(33));
}

#[test]
fn request_retry_is_bounded_even_when_no_headers_arrive() {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let server = Server::run(move |_| {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
            Reply::new(0, "")
        } else {
            Reply::new(200, "ok")
        }
    });
    let mut session = Session::connect(jar(), Default::default()).unwrap();
    session.test_origin = Some(server.base.clone());
    assert_eq!(
        session
            .html(&Url::parse(HOME).unwrap(), &Control::default())
            .unwrap(),
        "ok"
    );
}

#[cfg(feature = "loopback-tests")]
#[test]
fn head_validator_and_same_socket_cookie_separation() {
    let server = Server::run(|req| {
        if req.path.starts_with("/cdn/") {
            assert!(!req.headers.contains_key("cookie"));
            return match req.path.as_str() {
                "/cdn/test.ts" => Reply::new(302, "").header("Location", "/cdn/data.ts"),
                "/cdn/data.ts" => Reply::new(200, "ok"),
                "/cdn/return.ts" => {
                    Reply::new(302, "").header("Location", "https://ys.learnus.org/file.ts")
                }
                _ => panic!(),
            };
        }
        assert!(req.headers.contains_key("cookie"));
        match (req.method.as_str(), req.path.as_str()) {
            ("HEAD", "/mod/resource/view.php?id=1") => Reply::new(200, "")
                .header("Content-Length", "76")
                .header("Content-Type", "text/plain; charset=utf-8"),
            ("HEAD", "/forbidden") => Reply::new(403, ""),
            ("HEAD", "/unsupported") => Reply::new(501, ""),
            ("HEAD", "/missing") => Reply::new(404, ""),
            ("HEAD", "/busy") => Reply::new(429, "").header("Retry-After", "0"),
            ("HEAD", "/html") => Reply::new(200, "").header("Content-Type", "text/html"),
            ("HEAD", "/encoded") => Reply::new(200, "").header("Content-Encoding", "gzip"),
            ("GET", "/file.mp4") => {
                assert_eq!(req.headers["if-none-match"], "\"v1\"");
                Reply::new(304, "")
            }
            _ => panic!(),
        }
    });
    let cookies = jar();
    cookies.add_cookie_str("example=1; Path=/", &server.base);
    let mut s = Session::new(cookies).unwrap();
    for bad in [
        "http://192.0.2.1:8080/",
        "https://127.0.0.1:1234/",
        "http://127.0.0.1/",
        "http://foo@127.0.0.1:8080/",
    ] {
        assert_eq!(
            s.set_loopback(Url::parse(bad).unwrap()),
            Err(Fault::Restricted)
        )
    }
    s.set_loopback(server.base.clone()).unwrap();
    let base = Url::parse(HOME).unwrap();
    let ctrl = Control::default();
    let probe = |p: &str| s.known_size(&base.join(p).unwrap(), &ctrl);
    assert_eq!(probe("/mod/resource/view.php?id=1"), Ok(Some(76)));
    for path in [
        "/forbidden",
        "/unsupported",
        "/missing",
        "/html",
        "/encoded",
    ] {
        assert_eq!(probe(path), Ok(None));
    }
    assert_eq!(probe("/busy"), Err(Fault::Busy));
    assert_eq!(
        s.get(&base.join("file.mp4").unwrap(), &ctrl, Some("\"v1\""))
            .unwrap()
            .status(),
        304
    );
    let cdn = Url::parse("https://media.example.invalid/cdn/test.ts").unwrap();
    let (r, actual) = s.video_get(&cdn, &ctrl).unwrap();
    assert_eq!(r.text().unwrap(), "ok");
    assert_eq!(actual.path(), "/cdn/data.ts");
    assert_eq!(
        s.video_get(&cdn.join("return.ts").unwrap(), &ctrl).err(),
        Some(Fault::Restricted)
    );
    for path in [
        "",
        "http://ys.learnus.org/a",
        "https://external.invalid/file.ts",
        "../a\\b",
    ] {
        assert_eq!(media_join(&cdn, path), Err(Fault::Restricted))
    }
    assert!(
        media_allowed(&Url::parse("https://tqozw4vr7987.edge.naverncp.com/hls/part.ts").unwrap())
            .is_ok()
    );
    assert!(login_origin(&base));
    assert!(!login_origin(&cdn));
}
#[test]
fn sensitive_text_and_disallowed_controls() {
    let result=dashboard("<div class='course-box'><a class='course-link' href='/course/view.php?id=92'></a><div class='course-title'>https://example.invalid/login/?code=temporary</div></div>").unwrap();
    assert_eq!(result[0].name, "[redacted]");
    assert!(
        !serde_json::to_string(&result)
            .unwrap()
            .contains("temporary")
    );
    let u = Url::parse("https://ys.learnus.org/mod/resource/view.php?id=1").unwrap();
    for html in [
        "<div data-download=false><a download href='/pluginfile.php/21/mod_resource/content/x'>x</a></div>",
        "<div data-drm></div>",
    ] {
        assert_eq!(resource_download(&u, html), Err(Fault::Restricted));
    }
    assert_eq!(join(&u, ""), Err(Fault::Parse));
    assert_eq!(join(&u, "\\external.invalid"), Err(Fault::Restricted));
}

#[cfg(feature = "loopback-tests")]
#[test]
fn archive_cannot_consume_an_explicitly_denied_success_or_cache_hit() {
    let server = Server::run(|req| {
        let code = if req.headers.contains_key("if-none-match") {
            304
        } else {
            200
        };
        Reply::new(code, "synthetic")
            .header("X-Download-Allowed", "true")
            .header("X-Download-Allowed", "false")
    });
    let mut session = Session::new(jar()).unwrap();
    session.set_loopback(server.base.clone()).unwrap();
    let url = Url::parse(HOME)
        .unwrap()
        .join("/mod/resource/view.php?id=10")
        .unwrap();
    let ctrl = Control::default();
    assert_eq!(session.known_size(&url, &ctrl), Err(Fault::Restricted));
    for validator in [None, Some("\"etag\"")] {
        assert_eq!(
            session.get(&url, &ctrl, validator).err(),
            Some(Fault::Restricted)
        );
    }
}
