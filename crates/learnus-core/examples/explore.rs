use learnus_core::{CourseFilter, DetailOptions, LearnUsClient, Result};

fn main() -> Result<()> {
    let client = LearnUsClient::synthetic()?;
    let list = client.courses(CourseFilter {
        semester: Some("2026-2".into()),
    })?;
    for course in list.courses {
        println!("{} {}", course.id, course.name);
        let room = client.classroom(&course.id)?;
        for activity in room.items {
            println!("{} {}", activity.meta.key(), activity.meta.name);
        }
    }
    let detail = client.detail("42:a:21", DetailOptions::default())?;
    println!("{} {:?}", detail.title, detail.deadline);
    let receipt = client.stream("42:f:20", None, |chunk| {
        println!("{} bytes", chunk.len());
        Ok(())
    })?;
    println!("{}", receipt.sha256);
    client.close();
    Ok(())
}
