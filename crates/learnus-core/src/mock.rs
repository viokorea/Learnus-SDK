#![allow(dead_code)]
//! Test-only loopback provider for HTTP failure and retry scenarios.
use reqwest::Url;
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}
pub struct Response {
    code: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    body_delay: Duration,
    omit_length: bool,
}
impl Response {
    pub fn new(code: u16, body: impl Into<Vec<u8>>) -> Self {
        Self {
            code,
            headers: vec![],
            body: body.into(),
            body_delay: Duration::ZERO,
            omit_length: false,
        }
    }
    pub fn header(mut self, key: &str, value: &str) -> Self {
        self.headers.push((key.to_string(), value.to_string()));
        self
    }
    pub fn delay_body(mut self, delay: Duration) -> Self {
        self.body_delay = delay;
        self
    }
    pub fn without_length(mut self) -> Self {
        self.omit_length = true;
        self
    }
}

pub struct Server {
    pub base: Url,
    handle: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
}
impl Server {
    pub fn run(handler: impl Fn(Request) -> Response + Send + 'static) -> Self {
        Self::listen(move |socket| {
            respond(socket, &handler);
            None
        })
    }
    /// Concurrent peers are used only for measuring the worker limits.
    pub fn parallel(handler: impl Fn(Request) -> Response + Send + Sync + 'static) -> Self {
        let shared = Arc::new(handler);
        Self::listen(move |socket| {
            let handler = shared.clone();
            Some(thread::spawn(move || respond(socket, handler.as_ref())))
        })
    }
    fn listen(dispatch: impl Fn(TcpStream) -> Option<JoinHandle<()>> + Send + 'static) -> Self {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("http://{}/", socket.local_addr().unwrap())).unwrap();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let handle = thread::spawn(move || {
            let mut workers = vec![];
            for stream in socket.incoming() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { break };
                if let Some(worker) = dispatch(stream) {
                    workers.push(worker)
                }
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });
        Self {
            base,
            handle: Some(handle),
            stopped,
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", self.base.port().unwrap()));
        if let Some(handle) = self.handle.take() {
            let result = handle.join();
            if !thread::panicking() {
                result.unwrap()
            }
        }
    }
}

fn respond(mut stream: TcpStream, handler: &impl Fn(Request) -> Response) {
    stream
        .set_read_timeout(Some(Duration::from_secs(4)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut text = String::new();
    if reader.read_line(&mut text).unwrap_or_default() == 0 {
        return;
    }
    let mut words = text.split_whitespace();
    let method = words.next().unwrap().to_string();
    let path = words.next().unwrap().to_string();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or_default() == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; len];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let res = handler(Request {
        method,
        path,
        headers,
        body,
    });
    if res.code == 0 {
        return;
    }
    let mut header = format!("HTTP/1.1 {} Test\r\nConnection: close\r\n", res.code);
    if !res.omit_length
        && !res
            .headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-length"))
    {
        header.push_str(&format!("Content-Length: {}\r\n", res.body.len()));
    }
    for (k, v) in res.headers {
        header.push_str(&format!("{k}: {v}\r\n"))
    }
    header.push_str("\r\n");
    let _ = stream.write_all(header.as_bytes());
    if !res.body_delay.is_zero() {
        thread::sleep(res.body_delay);
    }
    let _ = stream.write_all(&res.body);
}
