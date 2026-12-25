//! Offline parser pipeline benchmark. See scripts/bench.py.
use learnus_core::*;
use std::{hint::black_box, io, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let count = args.next().unwrap().parse::<usize>().unwrap();
    let warmup = args.next().unwrap().parse::<usize>().unwrap();
    let client = LearnUsClient::synthetic().unwrap();
    let run = || {
        let list = client.courses(Default::default()).unwrap();
        let room = client.classroom(&list.courses[0].id).unwrap();
        let task = client.detail("42:a:21", Default::default()).unwrap();
        assert_eq!(
            (list.courses.len(), room.items.len(), task.attachments.len()),
            (4, 7, 1)
        );
        black_box((list, room, task));
    };
    for _ in 0..warmup {
        run();
    }
    let mut samples = Vec::with_capacity(count);
    for _ in 0..count {
        let start = Instant::now();
        run();
        samples.push(start.elapsed().as_nanos() as u64);
    }
    let start = Instant::now();
    for _ in 0..100000 {
        black_box(&client).cancel();
    }
    let cancel = start.elapsed().as_nanos() as f64 / 100000.;
    println!("{}", serde_json::json!({"ns":samples,"cancel_ns":cancel}));
    let _ = io::stdin().read_line(&mut String::new());
}
