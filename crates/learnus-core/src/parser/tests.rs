use super::*;

#[test]
fn distinguish_article_controls_from_a_login_or_locked_post() {
    let read =
        "<div class='ubboard_view'><div class='text_to_html'>공지</div></div><input type=password>";
    assert_eq!(check_page(read, true), Ok(()));
    assert_eq!(check_page(read, false), Err(Fault::Auth));
    assert_eq!(
        check_page("<input type=password>", true),
        Err(Fault::Forbidden)
    );
    assert_eq!(
        check_page(
            "<form action='/login/index.php'><input type=password></form>",
            true
        ),
        Err(Fault::Auth)
    );
    assert_eq!(
        check_page("<a class='btn-sso'></a>", true),
        Err(Fault::Auth)
    );
}
fn sample() -> Description {
    Description {
        course_id: "5".into(),
        course: "Example".into(),
        name: "Task".into(),
        week: "1".into(),
        sequence: None,
        lesson: None,
        post_number: None,
        id: "1".into(),
        kind: Kind::Assignment,
    }
}
fn course() -> Course {
    dashboard(
        r#"<div class="course-box"><a class="course-link" href="/course/view.php?id=5"></a>
            <div class="course-title"><h3>2026_20_자료구조</h3></div></div>"#,
    )
    .unwrap()
    .remove(0)
}
#[test]
fn deadline_only_assignment_and_notice_structure() {
    let mut task = Activity {
        restricted: false,
        meta: sample(),
        url: Url::parse("https://ys.learnus.org/mod/assign/view.php?id=1").unwrap(),
    };
    task.meta.kind = Kind::Assignment;
    let html = r#"<h2>보고서</h2><div id="intro"></div><div class="submissionstatustable"><table>
          <tr><td>제출 여부</td><td>제출 완료</td></tr><tr><td>채점 상황</td><td>별도 확인</td></tr>
          <tr><td>종료 일시</td><td>2026-11-10 23:59</td></tr>
          <tr><td>제출물 설명</td><td>비공개 설명</td></tr>
        </table></div>"#;
    for include in [false, true] {
        let data = detail(&task, html, true, include).unwrap();
        assert_eq!(data.deadline.as_deref(), Some("2026-11-10 23:59"));
        assert_eq!(
            data.submission_status.as_deref(),
            include.then_some("제출 완료")
        );
        assert!(data.body.is_empty() && data.attachments.is_empty());
    }
    assert_eq!(
        detail(&task, "<div id='intro'></div>", true, true).err(),
        Some(Fault::Empty)
    );
    task.meta.kind = Kind::Notice;
    let post = r#"<div class="ubboard_view"><div class="subject">공지</div>
          <div class="text_to_html"><p>첫 <strong>문단</strong>입니다.<br>둘째 줄</p><p>다음 문단</p>
          <ul><li>항목 1</li><li>항목 2</li></ul><table><tr><td>가</td><td>나</td></tr></table>
          <script>unsafe</script><p hidden>비공개</p></div></div>"#;
    assert_eq!(
        detail(&task, post, false, false).unwrap().body,
        "첫 문단입니다.\n둘째 줄\n다음 문단\n항목 1\n항목 2\n가\t나"
    );
}

#[test]
fn legacy_class_and_activities() {
    let c = course();
    assert_eq!(c.semester, "2026-2");
    let (a,b)=class_page(&c,r#"
          <div class="course-article-header"><div class="actions"><a class="btn-more" href="/mod/ubboard/view.php?id=44"></a></div></div>
          <li class="section"><h3 class="sectionname">2주차</h3><ul class="section img-text">
          <li class="activity modtype_ubfile"><div class="activityinstance"><a href="/mod/ubfile/view.php?id=40"><span class="instancename">문서<span class="accesshide">파일</span></span></a></div></li>
          <li class="activity modtype_assign"><div class="activityinstance"><a href="/mod/assign/view.php?id=41">과제</a></div></li>
          <li class="activity modtype_vod"><div class="activityinstance"><a href="/mod/vod/view.php?id=42">동영상</a></div></li>
          </ul></li>"#).unwrap();
    assert_eq!(a.len(), 3);
    assert_eq!(a[0].meta.name, "문서");
    assert_eq!(a[2].meta.kind, Kind::Video);
    assert_eq!(a[2].meta.sequence, Some([0, 2]));
    let (unassigned,_) = class_page(&c,r#"<li class="section"><ul><li class="activity modtype_resource"><div class="activityinstance"><a href="/mod/resource/view.php?id=65">자료</a></div></li></ul></li>"#).unwrap();
    assert_eq!(unassigned[0].meta.week, "주차 미지정");
    let assignment = r#"<h2>예제</h2><div id="intro"><p>실습</p>
          <script>ignore()</script><a href="/pluginfile.php/25/instructor/notes.pdf?token=test">첨부</a></div>
          <div class="fileuploadsubmission"><a href="/pluginfile.php/25/submission/mine.zip">제출</a></div>"#;
    let d = detail(&a[1], assignment, true, false).unwrap();
    assert_eq!(d.attachments.len(), 1);
    assert_eq!(d.body, "실습\n첨부");
    assert_eq!(
        detail(&a[1], assignment, true, true)
            .unwrap()
            .attachments
            .len(),
        2
    );
    assert!(
        detail(&a[1], assignment, false, false)
            .unwrap()
            .attachments
            .is_empty()
    );
    let board = b.into_iter().next().unwrap().url;
    let (p,count)=announcements(&c,&board,r#"<table class="ubboard_table"><tbody><tr><td>1</td><td><a href="article.php?id=44&amp;bwid=111">공지</a></td><td></td><td></td></tr></tbody></table>
                <ul class="pagination"><li><a class="page-link">3</a></li></ul>"#).unwrap();
    assert_eq!(p[0].meta.id, "111");
    assert_eq!(p[0].meta.post_number.as_deref(), Some("1"));
    assert_eq!(count, 3);
    let notice=detail(&p[0],r#"<div class="ubboard_view"><div class="subject">공지</div><div class="text_to_html">수업</div><ul class="files"><li><a href="/mod/ubboard/download.php?id=35">문서</a></li></ul></div>"#,true,false).unwrap();
    assert_eq!(notice.attachments.len(), 1);
    assert_eq!(notice.body, "수업");
    let (old,_)=announcements(&c,&board,r#"<ul class="article-list"><li class="article-list-item"><a href="/mod/ubboard/article.php?id=44&amp;bwid=112"><div class="article-subject">구형</div><div>2026</div></a></li></ul>"#).unwrap();
    assert_eq!(old[0].meta.name, "구형");
}
#[test]
fn shortcut_keeps_actual_topic_and_due_date_without_grade() {
    let c = course();
    let (list,_) = class_page(&c,r#"<body class="format-topics">
        <li class="section"><h3 class="sectionname">이번주 강의</h3>
        <ul><li class="activity modtype_resource"><div class="activityinstance"><a href="/mod/resource/view.php?id=8">바로가기</a></div></li></ul></li>
        <li class="section"><h3 class="sectionname">주제 A</h3><div class="sectiondate">2026-12-14 ~ 2026-12-20</div>
        <ul><li class="activity modtype_resource"><div class="activityinstance"><a href="/mod/resource/view.php?id=8">그래프</a></div>
        <div class="contentafterlink">강의 슬라이드</div></li>
        <li class="activity modtype_assign"><div class="activityinstance"><a href="/mod/assign/view.php?id=9">과제</a></div></li></ul></li>
        </body>"#).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].meta.week, "주제 A");
    let lesson = list[0].meta.lesson.as_ref().unwrap();
    assert!(lesson.topics);
    assert_eq!(lesson.title, "그래프");
    assert_eq!(lesson.summary, "강의 슬라이드");
    assert_eq!(lesson.period, "2026-12-14 ~ 2026-12-20");
    let data=detail(&list[1],r#"<div id="intro">과제 내용</div><div class="submissionstatustable">
        <table><tr><th>성적</th><td>89</td></tr><tr><th>종료 일시</th><td>2026-12-28 23:59</td></tr></table></div>"#,false,false).unwrap();
    assert_eq!(data.deadline.as_deref(), Some("2026-12-28 23:59"));
    assert_eq!(data.body, "과제 내용");
}
#[test]
fn nested_private_rows_never_become_instructor_files_or_description_text() {
    let mut meta = sample();
    meta.kind = Kind::Assignment;
    let activity = Activity {
        restricted: false,
        meta,
        url: Url::parse(HOME)
            .unwrap()
            .join("mod/assign/view.php?id=1")
            .unwrap(),
    };
    let html = r#"
            <div class="generalbox">본문
              <a href="/pluginfile.php/45/mod_assign/intro/guide.pdf">가이드</a>
              <a href="/pluginfile.php/45/mod_assign/intro/guide.pdf#page=2">같은 문서</a>
              <a href="/pluginfile.php/45/%61ssignsubmission_file/submission_files/outside.pdf">외부제출.pdf</a>
              <a href="https://example.invalid/pluginfile.php/45/notes">외부 참고</a>
              <div class="submissionstatustable">학번
                <div class="fileuploadsubmission"><a href="/pluginfile.php/45/submission/1">이름1.pdf</a></div>
                <div class="fileuploadsubmission"><a href="/pluginfile.php/45/submission/2">이름2.pdf</a></div>
                <a href="/pluginfile.php/45/feedback/comment">피드백</a>
              </div>
            </div>"#;
    for instructors in [true, false] {
        for submissions in [true, false] {
            let data = detail(&activity, html, instructors, submissions).unwrap();
            assert_eq!(data.body, "본문 가이드 같은 문서 외부 참고");
            assert_eq!(data.omitted_links, instructors as usize);
            assert_eq!(
                data.attachments.len(),
                instructors as usize + submissions as usize * 2
            );
            for link in &data.attachments {
                assert_eq!(link.url.host_str(), Some(HOST));
                if link.kind == AttachmentKind::Submission {
                    assert!(submissions && link.name.starts_with("이름"));
                } else {
                    assert!(instructors && link.name == "가이드");
                }
            }
        }
    }
}
#[test]
fn restricted_content_and_expiry() {
    let url = Url::parse(HOME).unwrap();
    for bad in [
        "javascript:alert(0)",
        "//ys.learnus.org.example/",
        "http://ys.learnus.org",
        "https://ys.learnus.org:444/",
        "https://a@ys.learnus.org",
        "file:///tmp",
        "/login.php",
    ] {
        assert!(join(&url, bad).is_err())
    }
    assert_eq!(
        dashboard("<a class='btn-sso'></a>").err(),
        Some(Fault::Auth)
    );
    assert_eq!(
        video_download(&url, "<video><source src='/playlist.m3u8'></video>").err(),
        Some(Fault::Restricted)
    );
    assert!(video_download(&url, "<a download href='/movie.mp4'>Download</a>").is_ok());
    assert!(
        video_download(
            &url,
            "<a download href='https://example.com/movie.mp4'>Download</a>"
        )
        .is_err()
    )
}

#[test]
fn expanded_labels_and_repeated_attachments_are_bounded() {
    let huge = "x".repeat(MAX_LABEL_BYTES + 1);
    let page = format!(
        "<div class='course-box'><a class='course-link' href='/course/view.php?id=5'></a><div class='course-title'>{huge}</div></div>"
    );
    assert_eq!(dashboard(&page).err(), Some(Fault::Limit));
    let room = format!("<li class='section'><div class='sectionname'>{huge}</div></li>");
    assert_eq!(class_page(&course(), &room).err(), Some(Fault::Limit));
    let mut many = String::from("<div id='intro'>text");
    for i in 0..=MAX_ATTACHMENTS {
        many.push_str(&format!(
            "<a href='/pluginfile.php/21/mod_assign/intro/{i}'>x</a>"
        ));
    }
    many.push_str("</div>");
    let a = Activity {
        meta: sample(),
        restricted: false,
        url: Url::parse(HOME).unwrap(),
    };
    assert_eq!(detail(&a, &many, true, false).err(), Some(Fault::Limit));
    assert_eq!(
        allowed(&a.url.join(&"a".repeat(MAX_LINK_BYTES)).unwrap()),
        Err(Fault::Limit)
    );
}

#[test]
fn hidden_or_disabled_links_are_never_file_candidates() {
    let task = Activity {
        meta: sample(),
        restricted: false,
        url: Url::parse(HOME).unwrap(),
    };
    let url = task.url.join("/mod/resource/view.php?id=2").unwrap();
    for attr in [
        "hidden",
        "aria-hidden='TRUE'",
        "style='color:red; display: none !important'",
        "aria-disabled=true",
        "disabled",
        "data-drm",
        "data-download=false",
        "data-region=access-restricted",
        "controlslist='nodownload'",
    ] {
        let html = format!(
            "<div id='intro'>Safe<div {attr}><a href='/pluginfile.php/21/mod_assign/intro/data'>label</a></div></div>"
        );
        let doc = detail(&task, &html, true, false).unwrap();
        assert!(doc.attachments.is_empty());
        assert_eq!(doc.omitted_links, 1);
        let landing = format!(
            "<div {attr}><a download href='/pluginfile.php/21/mod_resource/content/data'>label</a></div>"
        );
        assert!(resource_download(&url, &landing).is_err());
        assert!(video_download(&url, &landing).is_err());
    }
}

#[test]
fn inconsistent_attachment_authorization_never_yields_a_file() {
    let meta = Description {
        kind: Kind::Assignment,
        ..sample()
    };
    let activity = Activity {
        restricted: false,
        meta,
        url: Url::parse(HOME)
            .unwrap()
            .join("mod/assign/view.php?id=1")
            .unwrap(),
    };
    let file = "/pluginfile.php/21/mod_assign/intro/note.txt";
    let visible = format!("<a href='{file}'>ok</a>");
    for other in [
        format!("<a disabled href='{file}'>disabled</a>"),
        format!("<a href='{file}?variant=2'>ambiguous</a>"),
    ] {
        for row in [format!("{visible}{other}"), format!("{other}{visible}")] {
            let html = format!("<div id='intro'>Example {row}</div>");
            let data = detail(&activity, &html, true, false).unwrap();
            assert!(data.attachments.is_empty());
            assert!(data.omitted_links > 0);
        }
    }
    let page = Url::parse(HOME)
        .unwrap()
        .join("mod/resource/view.php?id=1")
        .unwrap();
    let resource = "/pluginfile.php/21/mod_resource/content/lecture.txt";
    let html = format!(
        "<a download href='{resource}'>ok</a><a download href='{resource}' aria-disabled='true'>unavailable</a>"
    );
    assert!(resource_download(&page, &html).is_err());
}

#[test]
fn display_redacts_credential_labels_and_encoded_urls() {
    for label in [
        "Session MoodleSession = EXAMPLE",
        "Authorization : Bearer EXAMPLE",
        "token = EXAMPLE",
        "X-Amz-Signature%3DEXAMPLE",
        "https%3A%2F%2Fexample.invalid%2Flogin%2FEXAMPLE",
        "refresh_token: EXAMPLE",
        "client_secret=EXAMPLE",
        "Set-Cookie: EXAMPLE",
    ] {
        assert_eq!(display(label), "[redacted]");
    }
    assert_eq!(display("OS: token bucket"), "OS: token bucket");
}
