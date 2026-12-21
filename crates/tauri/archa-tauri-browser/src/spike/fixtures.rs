use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MAX_HEADER_BYTES: usize = 64 * 1024;

const INDEX_HTML: &str = "<!doctype html><meta charset=utf-8><title>fixtures</title>\
<body><h1>Fixtures</h1><ul>\
<li><a href=\"/click\">/click</a></li>\
<li><a href=\"/dpi\">/dpi</a></li>\
<li><a href=\"/form\">/form</a></li>\
<li><a href=\"/cookie/set\">/cookie/set</a></li>\
<li><a href=\"/cookie/get\">/cookie/get</a></li>\
<li><a href=\"/oopif\">/oopif</a></li>\
<li><a href=\"/frame\">/frame</a></li>\
<li><a href=\"/color\">/color</a></li>\
<li><a href=\"/tall\">/tall</a></li>\
</ul></body>";

const CLICK_BODY: &str = "\
<button id=\"target\" style=\"position:absolute;left:200px;top:150px;width:120px;height:60px\">\
Target</button>\
<div id=\"second\" style=\"position:absolute;left:20px;top:20px;width:50px;height:50px;\
background:red\"></div>";

const DPI_BODY: &str = "\
<div id=\"s1\" style=\"position:absolute;left:10px;top:10px;width:40px;height:40px;\
background:#2563eb\"></div>\
<div id=\"s2\" style=\"position:absolute;left:300px;top:10px;width:40px;height:40px;\
background:#16a34a\"></div>\
<div id=\"s3\" style=\"position:absolute;left:10px;top:200px;width:40px;height:40px;\
background:#dc2626\"></div>\
<div id=\"s4\" style=\"position:absolute;left:300px;top:200px;width:40px;height:40px;\
background:#9333ea\"></div>\
<div id=\"info\" style=\"position:absolute;left:10px;top:250px\"></div>\
<script>\
function updateInfo(){\
document.getElementById('info').textContent=\
window.devicePixelRatio+' '+window.innerWidth+' x '+window.innerHeight;\
}\
window.addEventListener('load',updateInfo);\
window.addEventListener('resize',updateInfo);\
updateInfo();\
</script>";

const FRAME_BODY: &str = "\
<button id=\"inner\" style=\"position:absolute;left:20px;top:20px;width:100px;height:40px\">\
Inner</button>\
<div id=\"secret\" style=\"position:absolute;left:20px;top:80px\">secret-in-iframe</div>";

const FORM_HTML: &str = "<!doctype html><meta charset=utf-8><title>form</title>\
<body>\
<input id=\"name\" type=\"text\">\
<textarea id=\"note\"></textarea>\
<div id=\"out\"></div>\
<script>\
window.__keys=[];\
document.addEventListener('input',function(e){\
if(e.target&&typeof e.target.value==='string'){\
document.getElementById('out').textContent=e.target.value;\
}});\
document.addEventListener('keydown',function(e){\
window.__keys.push(e.key);\
});\
</script></body>";

const COLOR_HTML: &str = "<!doctype html><meta charset=utf-8><title>color</title>\
<style>html,body{margin:0;padding:0;width:100%;height:100%;background:#00b050;\
overflow:hidden}</style><body></body>";

const TALL_HTML: &str = "<!doctype html><meta charset=utf-8><title>tall</title>\
<style>body{margin:0}</style>\
<body>\
<div style=\"height:3000px;background:linear-gradient(#2563eb,#ef4444)\"></div>\
<div id=\"bottom\">bottom</div>\
</body>";

#[derive(Clone, Debug, PartialEq)]
pub struct ClickLog {
    pub page: String,
    pub x: f64,
    pub y: f64,
    pub trusted: bool,
    pub id: String,
    pub dpr: f64,
}

#[derive(Debug)]
struct ServerState {
    port: u16,
    clicks: Mutex<Vec<ClickLog>>,
}

#[derive(Debug, Clone)]
pub struct Fixtures {
    state: Arc<ServerState>,
}

impl Fixtures {
    /// Binds `127.0.0.1:0` and serves on background threads for the life of the process
    /// (threads may be detached).
    pub fn start() -> io::Result<Fixtures> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let state = Arc::new(ServerState {
            port,
            clicks: Mutex::new(Vec::new()),
        });
        let accept_state = Arc::clone(&state);
        std::thread::Builder::new()
            .name("fixtures-http".to_owned())
            .spawn(move || accept_loop(&listener, &accept_state))?;
        Ok(Self { state })
    }

    pub fn port(&self) -> u16 {
        self.state.port
    }

    /// `"http://localhost:{port}{path}"` (name host; used for top-level pages)
    pub fn url(&self, path: &str) -> String {
        format!("http://localhost:{}{path}", self.state.port)
    }

    /// `"http://127.0.0.1:{port}{path}"` (IP host; a different *site* than localhost, so an iframe
    /// from here is cross-origin AND cross-process)
    pub fn ip_url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.state.port)
    }

    /// Every click the pages reported via `GET /log`, oldest first.
    pub fn clicks(&self) -> Vec<ClickLog> {
        self.state
            .clicks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn clear_clicks(&self) {
        self.state
            .clicks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
}

fn accept_loop(listener: &TcpListener, state: &Arc<ServerState>) {
    for incoming in listener.incoming() {
        let Ok(stream) = incoming else {
            break;
        };
        let conn_state = Arc::clone(state);
        let _ = std::thread::Builder::new()
            .name("fixtures-conn".to_owned())
            .spawn(move || handle_connection(stream, &conn_state));
    }
}

struct HttpRequest {
    method: String,
    path: String,
    query: String,
    cookie: String,
}

fn handle_connection(mut stream: TcpStream, state: &ServerState) {
    let Some(raw) = read_http_head(&mut stream) else {
        write_response(
            &mut stream,
            "400 Bad Request",
            Some("text/plain; charset=utf-8"),
            &[],
            b"bad request",
        );
        return;
    };

    let Some(req) = parse_request(&raw) else {
        write_response(
            &mut stream,
            "400 Bad Request",
            Some("text/plain; charset=utf-8"),
            &[],
            b"bad request",
        );
        return;
    };

    if req.method != "GET" {
        write_response(
            &mut stream,
            "405 Method Not Allowed",
            Some("text/plain; charset=utf-8"),
            &[("Allow", "GET")],
            b"method not allowed",
        );
        return;
    }

    route_request(&mut stream, &req, state);
}

fn route_request(stream: &mut TcpStream, req: &HttpRequest, state: &ServerState) {
    match req.path.as_str() {
        "/" => write_html(stream, INDEX_HTML.as_bytes()),
        "/click" => {
            let html = click_page_html("click", "click", CLICK_BODY);
            write_html(stream, html.as_bytes());
        }
        "/dpi" => {
            let html = click_page_html("dpi", "dpi", DPI_BODY);
            write_html(stream, html.as_bytes());
        }
        "/form" => write_html(stream, FORM_HTML.as_bytes()),
        "/cookie/set" => write_response(
            stream,
            "200 OK",
            Some("text/plain; charset=utf-8"),
            &[
                ("Set-Cookie", "session=s1; Path=/"),
                ("Set-Cookie", "login=ok; Path=/; Max-Age=86400"),
            ],
            b"cookies set",
        ),
        "/cookie/get" => {
            let body = serde_json::json!({ "cookie": req.cookie }).to_string();
            write_response(
                stream,
                "200 OK",
                Some("application/json"),
                &[],
                body.as_bytes(),
            );
        }
        "/oopif" => {
            let html = oopif_html(state.port);
            write_html(stream, html.as_bytes());
        }
        "/frame" => {
            let html = click_page_html("frame", "frame", FRAME_BODY);
            write_html(stream, html.as_bytes());
        }
        "/color" => write_html(stream, COLOR_HTML.as_bytes()),
        "/tall" => write_html(stream, TALL_HTML.as_bytes()),
        "/log" => {
            let entry = parse_click_log(&req.query);
            state
                .clicks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(entry);
            write_response(stream, "204 No Content", None, &[], &[]);
        }
        _ => write_response(
            stream,
            "404 Not Found",
            Some("text/plain; charset=utf-8"),
            &[],
            b"not found",
        ),
    }
}

fn click_page_html(title: &str, page: &str, body_inner: &str) -> String {
    format!(
        "<!doctype html><meta charset=utf-8><title>{title}</title>\
<style>body{{margin:0}}</style>\
<body>{body_inner}\
<script>\
window.__clicks=[];\
document.addEventListener('click',function(e){{\
var id=(e.target&&e.target.id)||e.target.tagName||'';\
var dpr=window.devicePixelRatio;\
window.__clicks.push({{x:e.clientX,y:e.clientY,trusted:e.isTrusted,id:id,dpr:dpr}});\
fetch('/log?page={page}&x='+encodeURIComponent(e.clientX)\
+'&y='+encodeURIComponent(e.clientY)\
+'&trusted='+encodeURIComponent(e.isTrusted)\
+'&id='+encodeURIComponent(id)\
+'&dpr='+encodeURIComponent(dpr));\
}},true);\
</script></body>"
    )
}

fn oopif_html(port: u16) -> String {
    let frame_url = format!("http://127.0.0.1:{port}/frame");
    format!(
        "<!doctype html><meta charset=utf-8><title>oopif</title>\
<body><h1>OOPIF</h1>\
<button id=\"outer\">Outer</button>\
<iframe id=\"frame\" src=\"{frame_url}\" \
style=\"position:absolute;left:100px;top:200px;width:300px;height:200px;border:0\"></iframe>\
</body>"
    )
}

fn write_html(stream: &mut TcpStream, body: &[u8]) {
    write_response(
        stream,
        "200 OK",
        Some("text/html; charset=utf-8"),
        &[],
        body,
    );
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: Option<&str>,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) {
    let mut head = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
    if let Some(ct) = content_type {
        let _ = write!(head, "Content-Type: {ct}\r\n");
        let _ = write!(head, "Content-Length: {}\r\n", body.len());
    }
    for (name, value) in extra_headers {
        let _ = write!(head, "{name}: {value}\r\n");
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn read_http_head(stream: &mut TcpStream) -> Option<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return None,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    return Some(String::from_utf8_lossy(&buf[..end]).into_owned());
                }
                if buf.len() >= MAX_HEADER_BYTES {
                    return None;
                }
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

fn parse_request(raw: &str) -> Option<HttpRequest> {
    let mut lines = raw.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?;
    let _version = parts.next()?;

    let (raw_path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = percent_decode(raw_path);

    let mut cookies = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, value) = line.split_once(':')?;
        if name.trim().eq_ignore_ascii_case("cookie") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                cookies.push(trimmed.to_owned());
            }
        }
    }

    Some(HttpRequest {
        method,
        path,
        query: query.to_owned(),
        cookie: cookies.join("; "),
    })
}

fn parse_click_log(query: &str) -> ClickLog {
    let mut page = String::new();
    let mut x = 0.0;
    let mut y = 0.0;
    let mut trusted = false;
    let mut id = String::new();
    let mut dpr = 0.0;

    for (key, value) in parse_query(query) {
        match key.as_str() {
            "page" => page = value,
            "x" => x = parse_f64_or_zero(&value),
            "y" => y = parse_f64_or_zero(&value),
            "trusted" => trusted = value == "true",
            "id" => id = value,
            "dpr" => dpr = parse_f64_or_zero(&value),
            _ => {}
        }
    }

    ClickLog {
        page,
        x,
        y,
        trusted,
        id,
        dpr,
    }
}

fn parse_f64_or_zero(value: &str) -> f64 {
    value
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .unwrap_or(0.0)
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (k, v) = part.split_once('=').unwrap_or((part, ""));
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RawResponse {
        status_line: String,
        headers: Vec<(String, String)>,
        body: String,
    }

    fn send_get(port: u16, target: &str, extra_headers: &[(&str, &str)]) -> RawResponse {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
        for (name, value) in extra_headers {
            let _ = write!(req, "{name}: {value}\r\n");
        }
        req.push_str("Connection: close\r\n\r\n");
        stream.write_all(req.as_bytes()).unwrap();

        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).unwrap();
        let raw = String::from_utf8(buf).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap();
        let mut lines = head.split("\r\n");
        let status_line = lines.next().unwrap().to_owned();
        let headers = lines
            .filter_map(|line| {
                let (k, v) = line.split_once(':')?;
                Some((k.trim().to_owned(), v.trim().to_owned()))
            })
            .collect();
        RawResponse {
            status_line,
            headers,
            body: body.to_owned(),
        }
    }

    #[test]
    fn get_click_returns_200_and_target() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(fx.port(), "/click", &[]);
        assert!(resp.status_line.starts_with("HTTP/1.1 200"));
        assert!(resp.body.contains("target"));
    }

    #[test]
    fn get_log_records_click_and_clear_empties() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(
            fx.port(),
            "/log?page=click&x=210.5&y=170.25&trusted=true&id=my+btn%21&dpr=1.5",
            &[],
        );
        assert!(resp.status_line.starts_with("HTTP/1.1 204"));

        let clicks = fx.clicks();
        assert_eq!(clicks.len(), 1);
        assert_eq!(clicks[0].page, "click");
        assert!((clicks[0].x - 210.5).abs() < f64::EPSILON);
        assert!((clicks[0].y - 170.25).abs() < f64::EPSILON);
        assert!(clicks[0].trusted);
        assert_eq!(clicks[0].id, "my btn!");
        assert!((clicks[0].dpr - 1.5).abs() < f64::EPSILON);

        fx.clear_clicks();
        assert_eq!(fx.clicks().len(), 0);
    }

    #[test]
    fn cookie_set_sends_two_set_cookie_headers() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(fx.port(), "/cookie/set", &[]);
        assert!(resp.status_line.starts_with("HTTP/1.1 200"));
        assert_eq!(resp.body, "cookies set");

        let set_cookies: Vec<&str> = resp
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(set_cookies.len(), 2);
        assert!(set_cookies.iter().any(|v| v.contains("Max-Age=86400")));
    }

    #[test]
    fn cookie_get_echoes_cookie_header() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(
            fx.port(),
            "/cookie/get",
            &[("Cookie", "session=s1; login=ok")],
        );
        assert!(resp.status_line.starts_with("HTTP/1.1 200"));
        let json: serde_json::Value = serde_json::from_str(&resp.body).unwrap();
        assert_eq!(json["cookie"], "session=s1; login=ok");
    }

    #[test]
    fn unknown_path_returns_404() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(fx.port(), "/nope", &[]);
        assert!(resp.status_line.starts_with("HTTP/1.1 404"));
    }

    #[test]
    fn oopif_contains_ip_frame_url() {
        let fx = Fixtures::start().unwrap();
        let resp = send_get(fx.port(), "/oopif", &[]);
        assert!(resp.status_line.starts_with("HTTP/1.1 200"));
        assert!(resp.body.contains(&fx.ip_url("/frame")));
    }

    #[test]
    fn color_and_tall_return_200() {
        let fx = Fixtures::start().unwrap();
        let color = send_get(fx.port(), "/color", &[]);
        assert!(color.status_line.starts_with("HTTP/1.1 200"));
        let tall = send_get(fx.port(), "/tall", &[]);
        assert!(tall.status_line.starts_with("HTTP/1.1 200"));
    }
}
