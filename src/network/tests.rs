use super::PageNetwork;
use crate::{config, string, view, ULString, ULView};
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::ptr;
use std::sync::mpsc;
use std::time::Duration;

type Reply = (&'static str, &'static str, &'static [u8]);

struct Server {
    base: String,
    requests: mpsc::Receiver<String>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.worker.take().unwrap().join().unwrap();
    }
}

fn server(respond: fn(&str) -> Reply) -> Server {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let worker = std::thread::spawn(move || while !worker_stop.load(Ordering::Relaxed) {
        let stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(2));
                continue;
            }
            Err(err) => panic!("{err}"),
        };
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        if reader.read_line(&mut line).is_err() { continue; }
        let Some(path) = line.split_whitespace().nth(1).map(str::to_owned) else { continue; };
        loop {
            line.clear();
            if !reader.read_line(&mut line).is_ok_and(|n| n > 0) || line == "\r\n" { break; }
        }
        let (status, headers, body) = respond(&path);
        if tx.send(path).is_err() { break; }
        let stream = reader.get_mut();
        let _ = write!(stream, "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(body);
    });
    Server { base, requests: rx, stop, worker: Some(worker) }
}

#[test]
fn redirect_status_protocol_and_body_limit() {
    fn respond(path: &str) -> (&'static str, &'static str, &'static [u8]) {
        static BIG: [u8; 8 * 1024 * 1024 + 1] = [b'x'; 8 * 1024 * 1024 + 1];
        match path {
            "/start" => ("302 Found", "Location: nested/page?version=1#top\r\n", b""),
            "/nested/page?version=1" => ("200 OK", "", b"final"),
            "/blocked" => ("302 Found", "Location: file:///not-allowed\r\n", b""),
            "/loop" => ("302 Found", "Location: /loop\r\n", b""),
            "/big" => ("200 OK", "", &BIG),
            _ => ("404 Not Found", "", b""),
        }
    }
    let server = server(respond);
    let base = &server.base;
    let mut network = PageNetwork::new();
    let response = network.document(&format!("{base}/start")).ok().unwrap();
    assert_eq!(response.final_url.as_str(), format!("{base}/nested/page?version=1#top"));
    assert_eq!(response.body, b"final");
    assert_eq!(network.document(&format!("{base}/missing")).err().unwrap().code, 404);
    assert!(network.document(&format!("{base}/blocked")).err().unwrap().message.contains("scheme"));
    assert!(network.document(&format!("{base}/loop")).err().unwrap().message.contains("redirects"));
    assert!(network.document(&format!("{base}/big")).err().unwrap().message.contains("limit"));
}

#[derive(Default)]
struct Events {
    begin: usize,
    finish: usize,
    failure: i32,
}

unsafe extern "C" fn begin(data: *mut c_void, _: ULView, _: u64, _: bool, _: ULString) {
    // SAFETY: Registered by the test with a live Events pointer.
    unsafe { (*data.cast::<Events>()).begin += 1 };
}
unsafe extern "C" fn finish(data: *mut c_void, _: ULView, _: u64, _: bool, _: ULString) {
    // SAFETY: Registered by the test with a live Events pointer.
    unsafe { (*data.cast::<Events>()).finish += 1 };
}
unsafe extern "C" fn fail(data: *mut c_void, _: ULView, _: u64, _: bool, _: ULString, _: ULString, _: ULString, error: i32) {
    // SAFETY: Registered by the test with a live Events pointer.
    unsafe { (*data.cast::<Events>()).failure = error };
}

#[test]
fn navigation_reload_history_and_failure() {
    fn respond(path: &str) -> (&'static str, &'static str, &'static [u8]) {
        match path {
            "/start" => ("302 Found", "Location: /ui/index.html\r\n", b""),
            "/ui/index.html" => ("200 OK", "", b"<title>Remote</title><link rel=stylesheet href=old.css><script>var sequence='a'</script><script src=app.js></script><script>sequence+='c'</script><script type=module src=module.js></script>"),
            "/ui/old.css" => ("302 Found", "Location: /assets/main.css\r\n", b""),
            "/assets/main.css" => ("200 OK", "", b"@import 'theme/colors.css';"),
            "/assets/theme/colors.css" => ("200 OK", "", b"html,body{background:#112233;background-image:url(../pixel.gif)}"),
            "/assets/pixel.gif" => ("200 OK", "", b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b"),
            "/ui/app.js" => ("200 OK", "", b"sequence+='b'"),
            _ => ("404 Not Found", "", b""),
        }
    }
    let server = server(respond);
    let base = &server.base;
    let mut events = Events::default();
    let data = ptr::from_mut(&mut events).cast();
    // SAFETY: All owned handles are kept live for the operation and destroyed below.
    unsafe {
        let renderer = view::ulCreateRenderer(ptr::null_mut());
        let cfg = config::ulCreateViewConfig();
        let handle = view::ulCreateView(renderer, 32, 32, cfg, ptr::null_mut());
        assert!(!handle.is_null());
        view::ulViewSetBeginLoadingCallback(handle, Some(begin), data, None);
        view::ulViewSetFinishLoadingCallback(handle, Some(finish), data, None);
        view::ulViewSetFailLoadingCallback(handle, Some(fail), data, None);
        let start = string::owned_string(format!("{base}/start"));
        let local = string::owned_string("<title>Local</title>");
        view::ulViewLoadHTML(handle, local);
        view::ulViewLoadURL(handle, start);
        assert_eq!(string::string(view::ulViewGetURL(handle)), format!("{base}/ui/index.html"));
        assert_eq!(string::string(view::ulViewGetTitle(handle)), "Remote");
        assert!(view::ulViewCanGoBack(handle));
        #[cfg(all(feature = "html", feature = "javascript"))]
        {
            let script = string::owned_string("sequence");
            let result = view::ulViewEvaluateScript(handle, script, ptr::null_mut());
            assert_eq!(string::string(result), "abc");
            string::ulDestroyString(script);
        }
        view::ulViewReload(handle);
        view::ulViewGoBack(handle);
        assert_eq!(string::string(view::ulViewGetTitle(handle)), "Local");
        view::ulViewGoForward(handle);
        let missing = string::owned_string(format!("{base}/missing"));
        view::ulViewLoadURL(handle, missing);
        assert_eq!(string::string(view::ulViewGetTitle(handle)), "Remote");
        assert!(!view::ulViewIsLoading(handle));
        config::ulViewConfigSetEnableJavaScript(cfg, false);
        let no_js = view::ulCreateView(renderer, 32, 32, cfg, ptr::null_mut());
        view::ulViewLoadURL(no_js, start);
        view::ulDestroyView(no_js);
        for value in [start, local, missing] { string::ulDestroyString(value); }
        view::ulDestroyView(handle);
        config::ulDestroyViewConfig(cfg);
        view::ulDestroyRenderer(renderer);
    }
    assert_eq!((events.begin, events.finish, events.failure), (6, 5, 404));
    let paths: Vec<_> = server.requests.try_iter().collect();
    assert_eq!(paths.iter().filter(|path| *path == "/start").count(), 4);
    assert!(!paths.iter().any(|path| path == "/ui/module.js"));
    #[cfg(feature = "html")]
    assert_eq!(paths.iter().filter(|path| *path == "/assets/pixel.gif").count(), 4);
    assert_eq!(paths.iter().filter(|path| *path == "/ui/app.js").count(), if cfg!(all(feature = "html", feature = "javascript")) { 3 } else { 0 });
}
