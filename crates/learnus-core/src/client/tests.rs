use super::*;
use crate::{
    BUFFER_BYTES, HTML_LIMIT,
    mock::{Request, Response, Server},
    transport::jar,
};
use std::{
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

fn mock(handler: impl Fn(Request) -> Response + Send + 'static) -> (Server, Session) {
    let server = Server::run(handler);
    let mut s = Session::connect(jar(), RequestPolicy::default()).unwrap();
    s.test_origin = Some(server.base.clone());
    s.policy.min_interval = Duration::ZERO;
    (server, s)
}
fn home() -> Url {
    Url::parse(crate::HOME).unwrap()
}

#[test]
fn session_probe_is_one_get_never_caches_retries_or_follows_redirects() {
    for (status, expected) in [
        (200, Ok(())),
        (302, Err(Fault::Restricted)),
        (401, Err(Fault::Auth)),
        (500, Err(Fault::Network)),
    ] {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = calls.clone();
        let (_server, s) = mock(move |r| {
            assert_eq!(r.method, "GET");
            assert_eq!(r.path, "/");
            count.fetch_add(1, Ordering::SeqCst);
            Response::new(status, include_str!("../../fixtures/synthetic/home.html"))
                .header("Location", "/course/view.php?id=42")
        });
        let client = LearnUsClient::new(s, Arc::new(|_| false));
        assert_eq!(client.check_session(), expected);
        assert_eq!(client.classroom("42").err(), Some(Fault::Missing));
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}

#[test]
fn status_codes_retry_after_and_no_auth_retry() {
    for (status, expected) in [
        (401, Fault::Auth),
        (403, Fault::Forbidden),
        (404, Fault::Missing),
        (410, Fault::Missing),
        (429, Fault::Busy),
        (500, Fault::Network),
        (408, Fault::Timeout),
        (405, Fault::Unsupported),
    ] {
        let count = Arc::new(AtomicUsize::new(0));
        let calls = count.clone();
        let (_server, s) = mock(move |r| {
            assert_eq!(r.method, "GET");
            assert_eq!(r.path, "/");
            calls.fetch_add(1, Ordering::SeqCst);
            Response::new(status, "sensitive").header("Retry-After", "0")
        });
        assert_eq!(s.html(&home(), &Control::default()).err(), Some(expected));
        assert_eq!(
            count.load(Ordering::SeqCst),
            if matches!(status, 408 | 429 | 500) {
                3
            } else {
                1
            }
        );
    }
    let (_server, s) = mock(|_| Response::new(503, "").header("Retry-After", "3600"));
    for _ in 0..2 {
        assert_eq!(
            s.html(&home(), &Control::default()).err(),
            Some(Fault::Busy)
        );
    }
    let count = AtomicUsize::new(0);
    let (_server, s) = mock(move |_| {
        if count.fetch_add(1, Ordering::SeqCst) == 0 {
            Response::new(429, "").header("Retry-After", "0")
        } else {
            Response::new(200, "ok")
        }
    });
    assert_eq!(s.html(&home(), &Control::default()).unwrap(), "ok");
}

#[test]
fn redirects_check_each_origin_and_route() {
    for (location, expected) in [
        ("https://external.invalid/target", Fault::Restricted),
        ("//ys.learnus.org.invalid/", Fault::Restricted),
        ("http://ys.learnus.org/", Fault::Restricted),
        ("/admin/index.php", Fault::Restricted),
        ("/course/view.php?id=1&action=edit", Fault::Restricted),
        ("/course/view.php?id=42&id=1", Fault::Restricted),
        ("/%6cogin/index.php", Fault::Auth),
        ("https://infra.yonsei.ac.kr/", Fault::Auth),
        ("/", Fault::Restricted),
    ] {
        let (_server, s) = mock(move |r| {
            assert_eq!(r.path, "/");
            Response::new(302, "").header("Location", location)
        });
        assert_eq!(s.html(&home(), &Control::default()).err(), Some(expected));
    }
    let (_server, s) = mock(|r| match r.path.as_str() {
        "/" => Response::new(307, "").header("Location", "/course/view.php?id=42"),
        "/course/view.php?id=42" => Response::new(200, "ok"),
        _ => panic!(),
    });
    assert_eq!(s.html(&home(), &Control::default()).unwrap(), "ok");
}
#[test]
fn malformed_expired_truncated_oversized_timeout() {
    for (body, expected) in [
        (b"<input type=PASSWORD>".to_vec(), Fault::Auth),
        (vec![255], Fault::Parse),
        (vec![], Fault::Parse),
    ] {
        let (_server, s) = mock(move |_| Response::new(200, body.clone()));
        assert_eq!(s.home_courses(&Control::default()).err(), Some(expected));
    }
    for (length, expected) in [(HTML_LIMIT + 1, Fault::Limit), (100, Fault::Partial)] {
        let (_server, s) = mock(move |_| {
            Response::new(200, "short").header("Content-Length", &length.to_string())
        });
        assert_eq!(s.html(&home(), &Control::default()).err(), Some(expected));
    }
    let server = Server::run(|_| {
        thread::sleep(Duration::from_millis(250));
        Response::new(200, "late")
    });
    let mut session = Session::connect(
        jar(),
        RequestPolicy {
            timeout: Duration::from_millis(75),
            retries: 0,
            ..Default::default()
        },
    )
    .unwrap();
    session.test_origin = Some(server.base.clone());
    assert_eq!(
        session.html(&home(), &Control::default()).err(),
        Some(Fault::Timeout)
    );
}

#[test]
fn response_owns_permit_and_wait_is_cancellable() {
    let (_server, mut s) = mock(|_| Response::new(200, "body"));
    s.policy.concurrency = 1;
    let hold = s.get(&home(), &Control::default(), None).unwrap();
    let ctrl = Control::default();
    let worker = ctrl.clone();
    let other = s.clone();
    let join = thread::spawn(move || other.html(&home(), &worker));
    thread::sleep(Duration::from_millis(60));
    ctrl.cancel();
    assert_eq!(join.join().unwrap().err(), Some(Fault::Cancelled));
    drop(hold);
    s.policy.min_interval = Duration::from_millis(200);
    let start = Instant::now();
    for _ in 0..2 {
        assert_eq!(s.html(&home(), &Control::default()).unwrap(), "body")
    }
    assert!(start.elapsed() >= Duration::from_millis(190));
}
#[test]
fn cancel_during_retry_and_network_drop() {
    let (tx, rx) = std::sync::mpsc::channel();
    let (_server, s) = mock(move |_| {
        tx.send(()).unwrap();
        Response::new(429, "").header("Retry-After", "30")
    });
    let ctrl = Control::default();
    let other = ctrl.clone();
    let worker = thread::spawn(move || s.html(&home(), &other));
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    ctrl.cancel();
    assert_eq!(worker.join().unwrap().err(), Some(Fault::Cancelled));
    let (_server, mut s) = mock(|_| Response::new(0, ""));
    s.policy.retries = 0;
    assert_eq!(
        s.html(&home(), &Control::default()).err(),
        Some(Fault::Network)
    );
}

#[test]
fn store_isolation_and_no_error_context() {
    let (server, s) = mock(|r| {
        if r.headers.contains_key("cookie") {
            Response::new(403, "no")
        } else {
            Response::new(200, "new").header("Set-Cookie", "demo=opaque; Path=/")
        }
    });
    let ctrl = Control::default();
    assert_eq!(s.html(&home(), &ctrl).unwrap(), "new");
    let err = s.html(&home(), &ctrl).unwrap_err();
    assert_eq!(format!("{err:?}/{err}"), "Forbidden/forbidden");
    let mut other = Session::connect(jar(), RequestPolicy::default()).unwrap();
    other.test_origin = Some(server.base.clone());
    assert_eq!(other.html(&home(), &ctrl).unwrap(), "new");
    let c = LearnUsClient::new(other, Arc::new(|_| false));
    assert_eq!(format!("{c:?}"), "LearnUsClient(<redacted>)");
}

fn file_client(handler: impl Fn(Request) -> Response + Send + 'static) -> (Server, LearnUsClient) {
    let (server, mut s) = mock(move |r| match r.path.as_str() {
        "/" => Response::new(200, include_str!("../../fixtures/synthetic/home.html")),
        "/local/ubion/user/index.php?year=all&semester=all" => {
            Response::new(200, include_str!("../../fixtures/synthetic/history.html"))
        }
        "/course/view.php?id=42" => Response::new(
            200,
            "<li class='section'><ul><li class='activity modtype_resource'><div class='activityinstance'><a href='/mod/resource/view.php?id=20'>test</a></div></li></ul></li>",
        ),
        "/mod/resource/view.php?id=20" => handler(r),
        _ => panic!(),
    });
    s.policy.concurrency = 1;
    let c = LearnUsClient::new(s, Arc::new(|_| true));
    c.courses(Default::default()).unwrap();
    c.classroom("42").unwrap();
    (server, c)
}
fn file(data: impl Into<Vec<u8>>) -> Response {
    Response::new(200, data)
        .header("Content-Type", "application/octet-stream")
        .header("Content-Disposition", "attachment; filename=x")
}
const KEY: &str = "42:f:20";
#[test]
fn bounded_large_file_hash_truncation_and_cleanup() {
    const SIZE: usize = 16 * 1024 * 1024 + 71;
    let (_server, c) = file_client(|_| file(vec![37; SIZE]));
    let mut max = 0;
    let receipt = c
        .stream(KEY, None, |v| {
            max = max.max(v.len());
            Ok(())
        })
        .unwrap();
    assert!(max > 0 && max <= BUFFER_BYTES);
    assert_eq!(receipt.bytes, SIZE as u64);
    assert_eq!(receipt.sha256, crate::policy::digest(vec![37; SIZE]));
    assert_eq!(
        c.stream(KEY, None, |_| Err(Fault::Sink)).err(),
        Some(Fault::Sink)
    );
    assert_eq!(
        c.stream(KEY, None, |_| {
            c.cancel();
            Ok(())
        })
        .err(),
        Some(Fault::Cancelled)
    );
    let (_server, c) = file_client(|_| file("short").header("Content-Length", "2000"));
    assert_eq!(c.stream(KEY, None, |_| Ok(())).err(), Some(Fault::Partial));
}
#[test]
fn metadata_never_falls_back_and_body_rechecks_permissions() {
    let (_server, c) = file_client(|r| {
        if r.method == "HEAD" {
            Response::new(405, "")
        } else {
            panic!()
        }
    });
    assert_eq!(c.metadata(KEY, None).unwrap().content_length, None);
    for header in ["inline", "attachmentx", ""] {
        let (_server, c) = file_client(move |r| {
            if r.method == "HEAD" {
                file("").header("Content-Length", "12")
            } else {
                Response::new(200, "blocked")
                    .header("Content-Type", "text/plain")
                    .header("Content-Disposition", header)
            }
        });
        assert_eq!(c.metadata(KEY, None).unwrap().content_length, Some(12));
        assert_eq!(
            c.stream(KEY, None, |_| panic!()).err(),
            Some(Fault::Restricted)
        );
    }
    let (_server, c) = file_client(|_| file("blocked").header("X-Download-Allowed", "false"));
    assert_eq!(
        c.stream(KEY, None, |_| panic!()).err(),
        Some(Fault::Restricted)
    );
}

#[test]
fn failed_rediscovery_drops_old_enrollments_and_file_references() {
    let home_calls = AtomicUsize::new(0);
    let room_calls = AtomicUsize::new(0);
    let (_server, s) = mock(move |r| match r.path.as_str() {
        "/" if home_calls.fetch_add(1, Ordering::SeqCst) == 0 => {
            Response::new(200, include_str!("../../fixtures/synthetic/home.html"))
        }
        "/course/view.php?id=42" if room_calls.fetch_add(1, Ordering::SeqCst) == 0 => {
            Response::new(
                200,
                "<li class=section><ul><li class='activity modtype_resource'><div class=activityinstance><a href='/mod/resource/view.php?id=20'>File</a></div></li></ul></li>",
            )
        }
        "/local/ubion/user/index.php?year=all&semester=all" => {
            Response::new(200, include_str!("../../fixtures/synthetic/history.html"))
        }
        _ => Response::new(403, "denied"),
    });
    let c = LearnUsClient::new(s, Arc::new(|_| true));
    c.courses(Default::default()).unwrap();
    assert_eq!(c.classroom("42").unwrap().items.len(), 1);
    assert_eq!(c.classroom("42").err(), Some(Fault::Forbidden));
    assert_eq!(c.metadata(KEY, None).err(), Some(Fault::Missing));
    assert_eq!(c.courses(Default::default()).err(), Some(Fault::Forbidden));
    assert_eq!(c.classroom("42").err(), Some(Fault::Missing));
}

#[test]
fn slower_room_response_cannot_restore_an_older_permission() {
    let calls = AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel();
    let (resume, wait) = std::sync::mpsc::channel();
    let wait = std::sync::Mutex::new(wait);
    let server = Server::parallel(move |r| match r.path.as_str() {
        "/" => Response::new(200, include_str!("../../fixtures/synthetic/home.html")),
        "/local/ubion/user/index.php?year=all&semester=all" => {
            Response::new(200, include_str!("../../fixtures/synthetic/history.html"))
        }
        "/course/view.php?id=42" => {
            let attr = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                tx.send(()).unwrap();
                wait.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap();
                ""
            } else {
                "disabled"
            };
            Response::new(
                200,
                format!(
                    "<li class=section><ul><li class='activity modtype_resource'><div class=activityinstance><a {attr} href='/mod/resource/view.php?id=20'>File</a></div></li></ul></li>"
                ),
            )
        }
        _ => panic!("unexpected network request"),
    });
    let mut session = Session::connect(jar(), Default::default()).unwrap();
    session.test_origin = Some(server.base.clone());
    session.policy.min_interval = Duration::ZERO;
    let c = Arc::new(LearnUsClient::new(session, Arc::new(|_| true)));
    c.courses(Default::default()).unwrap();
    let other = c.clone();
    let prior = thread::spawn(move || other.classroom("42"));
    rx.recv_timeout(Duration::from_secs(5)).unwrap();
    let latest = c.classroom("42");
    resume.send(()).unwrap();
    let first = prior.join().unwrap();
    assert!(latest.unwrap().items[0].restricted);
    assert_eq!(first.err(), Some(Fault::Missing));
    assert_eq!(c.metadata(KEY, None).err(), Some(Fault::Restricted));
}

#[test]
fn body_timeout_and_cancellation_take_precedence_over_disconnect() {
    let server = Server::run(|_| Response::new(200, "slow").delay_body(Duration::from_millis(300)));
    let mut s = Session::connect(
        jar(),
        RequestPolicy {
            timeout: Duration::from_millis(100),
            retries: 0,
            ..Default::default()
        },
    )
    .unwrap();
    s.test_origin = Some(server.base.clone());
    assert_eq!(
        s.html(&home(), &Control::default()).err(),
        Some(Fault::Timeout)
    );

    let (tx, rx) = std::sync::mpsc::channel();
    let (_server, mut s) = mock(move |_| {
        tx.send(()).unwrap();
        thread::sleep(Duration::from_millis(80));
        Response::new(0, "")
    });
    s.policy.retries = 0;
    let ctrl = Control::default();
    let other = ctrl.clone();
    let worker = thread::spawn(move || s.html(&home(), &other));
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    ctrl.cancel();
    assert_eq!(worker.join().unwrap(), Err(Fault::Cancelled));
}

#[test]
fn conflicting_download_metadata_or_redirect_must_not_deliver_bytes() {
    for (name, value) in [
        ("Content-Type", "text/html"),
        ("Content-Disposition", "inline"),
        ("Content-Encoding", "gzip"),
        ("Content-Range", "bytes 0-3/50"),
        ("X-Download-Allowed", "false"),
    ] {
        let (_server, c) = file_client(move |_| {
            file("nope")
                .header("X-Download-Allowed", "true")
                .header(name, value)
        });
        assert_eq!(
            c.stream(KEY, None, |_| panic!()).err(),
            Some(Fault::Restricted)
        );
    }
    let (_server, c) = file_client(|_| {
        Response::new(302, "").header(
            "Location",
            "/pluginfile.php/21/assignsubmission_file/submission_files/1/data",
        )
    });
    assert_eq!(
        c.stream(KEY, None, |_| panic!()).err(),
        Some(Fault::Restricted)
    );
}

fn gated_client(
    expected: Option<AttachmentKind>,
) -> (
    Arc<LearnUsClient>,
    std::sync::mpsc::Receiver<()>,
    Arc<std::sync::Barrier>,
) {
    let (tx, rx) = std::sync::mpsc::channel();
    let resume = Arc::new(std::sync::Barrier::new(2));
    let other = resume.clone();
    let client = Arc::new(LearnUsClient::new(
        Session::synthetic(Default::default()).unwrap(),
        Arc::new(move |req| {
            assert_eq!(req.kind, expected);
            tx.send(()).unwrap();
            other.wait();
            true
        }),
    ));
    client.courses(Default::default()).unwrap();
    client.classroom("42").unwrap();
    (client, rx, resume)
}

#[test]
fn grant_for_a_stale_file_does_not_dispatch() {
    let (client, rx, resume) = gated_client(None);
    let other = client.clone();
    let task = thread::spawn(move || other.stream(KEY, None, |_| panic!()));
    rx.recv_timeout(Duration::from_secs(3)).unwrap();
    let refreshed = client.classroom("42");
    resume.wait();
    refreshed.unwrap();
    assert_eq!(task.join().unwrap().err(), Some(Fault::Missing));
}

#[test]
fn late_submission_result_cannot_repopulate_an_updated_index() {
    for refresh_room in [true, false] {
        let (client, rx, resume) = gated_client(Some(AttachmentKind::Submission));
        let other = client.clone();
        let task = thread::spawn(move || {
            other.detail(
                "42:a:21",
                DetailOptions {
                    attachments: false,
                    submissions: true,
                },
            )
        });
        rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let refreshed = if refresh_room {
            client.classroom("42").map(|_| ())
        } else {
            client.detail("42:a:21", Default::default()).map(|_| ())
        };
        resume.wait();
        refreshed.unwrap();
        assert_eq!(task.join().unwrap().err(), Some(Fault::Missing));
        assert_eq!(
            client.access(|s| Ok(s.index.attachment_count)).unwrap(),
            usize::from(!refresh_room)
        );
    }
}

#[test]
fn unknown_and_zero_length_backed_by_counted_limits() {
    let (_server, c) = file_client(|_| file("").header("Content-Length", "0"));
    assert_eq!(c.metadata(KEY, None).unwrap().content_length, Some(0));
    assert_eq!(c.stream(KEY, None, |_| panic!()).unwrap().bytes, 0);
    let (_server, c) = file_client(|_| file("123456789").without_length());
    assert_eq!(c.metadata(KEY, None).unwrap().content_length, None);
    assert_eq!(c.stream(KEY, None, |_| Ok(())).unwrap().bytes, 9);
    c.access(|s| {
        s.session.policy.max_file_bytes = 8;
        Ok(())
    })
    .unwrap();
    let mut total = 0;
    assert_eq!(
        c.stream(KEY, None, |v| {
            total += v.len();
            Ok(())
        })
        .err(),
        Some(Fault::Limit)
    );
    assert!(total <= 8);
}

#[test]
fn server_denial_precedes_landing_page_and_redirect_handling() {
    for status in [200, 302] {
        let (_server, c) = file_client(move |_| {
            Response::new(
                status,
                include_str!("../../fixtures/synthetic/resource.html"),
            )
            .header("Content-Type", "text/html")
            .header(
                "Location",
                "/pluginfile.php/20/mod_resource/content/notes.txt",
            )
            .header("X-Download-Allowed", "false")
        });
        assert_eq!(c.metadata(KEY, None).err(), Some(Fault::Restricted));
        assert_eq!(
            c.stream(KEY, None, |_| panic!()).err(),
            Some(Fault::Restricted)
        );
    }
}

#[test]
fn unrepresentable_retry_after_does_not_trigger_more_requests() {
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let (_server, s) = mock(move |_| {
        calls.fetch_add(1, Ordering::SeqCst);
        Response::new(429, "").header("Retry-After", "184467440737095516160")
    });
    for _ in 0..2 {
        assert_eq!(s.html(&home(), &Control::default()), Err(Fault::Busy));
    }
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
#[test]
fn default_deny_and_opaque_submission_policy() {
    let c = LearnUsClient::new(
        Session::synthetic(Default::default()).unwrap(),
        Arc::new(|_| false),
    );
    c.courses(Default::default()).unwrap();
    c.classroom("42").unwrap();
    let d = c
        .detail(
            "42:a:21",
            DetailOptions {
                attachments: false,
                submissions: true,
            },
        )
        .unwrap();
    assert!(d.attachments.is_empty());
    assert_eq!(d.omitted_links, 1);
    assert_eq!(
        c.stream(KEY, None, |_| panic!()).err(),
        Some(Fault::Restricted)
    );
}
