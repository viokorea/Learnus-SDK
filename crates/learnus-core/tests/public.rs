use learnus_core::*;
use std::sync::Arc;

#[test]
fn shared_ids_history_unicode_boards_and_partial_success() -> Result<()> {
    let c = LearnUsClient::synthetic()?;
    let list = c.courses(Default::default())?;
    assert_eq!(list.warning, None);
    assert_eq!(
        list.courses
            .iter()
            .map(|c| c.semester.as_str())
            .collect::<Vec<_>>(),
        ["2026-2", "2025-Winter", "비교과", "기타"]
    );
    assert_eq!(list.courses[0].name, "자료구조");
    let room = c.classroom("42")?;
    assert_eq!(
        room.boards.iter().map(|b| b.count).collect::<Vec<_>>(),
        [2, 0, 1]
    );
    assert_eq!(
        room.items.iter().map(|a| a.meta.key()).collect::<Vec<_>>(),
        [
            "42:f:20",
            "42:a:21",
            "42:v:22",
            "42:f:23",
            "42:n:31",
            "42:n:30",
            "42:p:12-31"
        ]
    );
    let json = serde_json::to_string(&room).unwrap();
    assert!(!json.contains("https:") && !json.contains("url"));
    assert!(room.items[0].meta.lesson.as_ref().unwrap().topics);
    assert_eq!(
        c.detail("42:n:31", Default::default())?.body,
        "안녕하세요.\nWelcome!"
    );
    assert_eq!(c.classroom("99")?.warning, Some(Fault::Forbidden));
    assert!(c.classroom("7")?.items.is_empty());
    assert_eq!(c.classroom("100").err(), Some(Fault::Expired));
    assert_eq!(c.classroom("42").err(), Some(Fault::Missing));
    Ok(())
}

#[test]
fn explicit_submissions_and_client_isolation() -> Result<()> {
    let c = LearnUsClient::synthetic()?;
    let other = LearnUsClient::synthetic()?;
    let key = "42:a:21";
    for client in [&c, &other] {
        client.courses(Default::default())?;
        client.classroom("42")?;
    }
    let task = c.detail(key, Default::default())?;
    assert_eq!(task.submission_status, None);
    assert_eq!(task.deadline.as_deref(), Some("2026-09-08 23:59"));
    assert!(!serde_json::to_string(&task).unwrap().contains("mine.txt"));
    let task = c.detail(
        key,
        DetailOptions {
            attachments: false,
            submissions: true,
        },
    )?;
    assert_eq!(task.submission_status.as_deref(), Some("제출 완료"));
    assert_eq!(task.attachments.len(), 1);
    let id = Some(task.attachments[0].id.as_str());
    assert_eq!(c.metadata(key, id)?.content_length, Some(24));
    assert_eq!(other.metadata(key, id).err(), Some(Fault::Missing));
    c.detail(key, Default::default())?;
    assert_eq!(c.metadata(key, id).err(), Some(Fault::Missing));
    c.close();
    c.close();
    assert_eq!(c.courses(Default::default()).err(), Some(Fault::Closed));
    assert!(other.classroom("42").is_ok());
    Ok(())
}
#[test]
fn deny_without_permission_and_stop_on_callback_error() -> Result<()> {
    assert_eq!(LearnUsClient::builder().build().err(), Some(Fault::Auth));
    let client = LearnUsClient::synthetic()?;
    assert_eq!(
        client
            .courses(CourseFilter {
                semester: Some("2026/2".into())
            })
            .err(),
        Some(Fault::Invalid)
    );
    assert_eq!(
        client
            .courses(CourseFilter {
                semester: Some("2026-2".into())
            })?
            .courses
            .len(),
        1
    );
    client.classroom("42")?;
    assert_eq!(
        client.detail("42:f:20", Default::default()).err(),
        Some(Fault::Unsupported)
    );
    assert_eq!(client.metadata("42:f:20", None)?.content_length, None);
    for key in ["42:f:23", "42:v:22", "42:a:21"] {
        assert_eq!(
            client.stream(key, None, |_| panic!()).err(),
            Some(Fault::Restricted)
        );
    }
    assert_eq!(
        client.stream("42:f:20", None, |_| Err(Fault::Sink)).err(),
        Some(Fault::Sink)
    );
    let receipt = client.stream("42:f:20", None, |_| Ok(()))?;
    assert_eq!(receipt.bytes, 24);
    assert_eq!(
        receipt.sha256,
        "88f668fbb8bd18232178a725c57c8368e1988f40b82e5f1ec5d3269598d3d109"
    );
    let c = Arc::new(client);
    let other = c.clone();
    std::thread::spawn(move || other.cancel()).join().unwrap();
    assert_eq!(c.classroom("42").err(), Some(Fault::Cancelled));
    Ok(())
}

#[test]
fn policy_bounds_and_partial_pagination() -> Result<()> {
    for p in [
        RequestPolicy {
            concurrency: 0,
            ..Default::default()
        },
        RequestPolicy {
            max_pages: 501,
            ..Default::default()
        },
        RequestPolicy {
            retries: 3,
            ..Default::default()
        },
    ] {
        assert_eq!(
            LearnUsClient::builder().request_policy(p).synthetic().err(),
            Some(Fault::Invalid)
        );
    }
    let c = LearnUsClient::builder()
        .request_policy(RequestPolicy {
            max_pages: 1,
            max_file_bytes: 10,
            ..Default::default()
        })
        .synthetic()?;
    c.courses(Default::default())?;
    let room = c.classroom("42")?;
    assert_eq!(room.warning, Some(Fault::Limit));
    assert_eq!(room.items.len(), 5);
    assert_eq!(
        c.stream("42:f:20", None, |_| panic!()).err(),
        Some(Fault::Limit)
    );
    Ok(())
}
