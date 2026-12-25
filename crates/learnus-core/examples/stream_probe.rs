//! Used by scripts/stream.py. Only built with the loopback test adapter.
use learnus_core::{BUFFER_BYTES, Fault, LearnUsClient};
use std::{io, time::Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let client = LearnUsClient::loopback_fixture(args.next().unwrap().parse().unwrap()).unwrap();
    let cancel = args.next().as_deref() == Some("cancel");
    client.courses(Default::default()).unwrap();
    client.classroom("42").unwrap();
    let mut max = 0;
    let mut received = 0usize;
    let mut stop = None;
    let start = Instant::now();
    let got = client.stream("42:f:20", None, |chunk| {
        max = max.max(chunk.len());
        received += chunk.len();
        if cancel && received >= 1024 * 1024 {
            stop = Some(Instant::now());
            client.cancel();
        }
        Ok(())
    });
    let elapsed = start.elapsed().as_nanos() as u64;
    let cancel_ns = stop.map(|s| s.elapsed().as_nanos() as u64);
    assert!(max > 0 && max <= BUFFER_BYTES);
    if cancel {
        assert_eq!(got.as_ref().err(), Some(&Fault::Cancelled));
    }
    client.close();
    println!(
        "{}",
        serde_json::json!({"ns":elapsed,"received":received,"max_chunk":max,"receipt":got.ok(),"cancel_ns":cancel_ns})
    );
    let _ = io::stdin().read_line(&mut String::new());
}
