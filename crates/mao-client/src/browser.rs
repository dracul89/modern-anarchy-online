//! The in-game web pages: GUI.dll's `BrowserWindow_c` (its `Initialize` 0x1010fdb8), an Awesomium page there and a WebView2
//! page here (wry), laid over the game window where the window's frame leaves room for it.
//!
//! The original's modes: 1 the item store, **2 the market** (the market terminal: its use runs the spell 0xcf7b "open a client
//! window" with window 0, Gamecode FUN_100a9cf4 → GUI.dll FUN_1002e2fe → `BrowserWindow_c(2)`), 3 customer service, 4 the daily
//! rewards. Each has a home page (`GetHomeURL` 0x1010fc05) and sends the game's own headers to its site's pages (a header
//! definition "Anarchy" and a rule for the site, `AddHTTPHeaderDef` / `AddHTTPHeaderRule`):
//!
//! | header | value |
//! |---|---|
//! | `X-Anarchy-CharacterID` | the character (`InputConfig_t`'s +0xdc) |
//! | `X-Anarchy-PlayerID` | the account (`Client_t::s_nPlayerID`, from the login ticket) |
//! | `X-Anarchy-DimensionType` | `Client_t::s_nEventServerType` (the ticket's) |
//! | `X-Anarchy-Cookie` | `s_nCookie1 s_nCookie2` (the ticket's key) |
//! | `X-Anarchy-ServerID` | the server the messages come from (`Client_t`'s +0xac) |
//! | `X-Anarchy-Appearance` | stats 59, 4, 47 and 64 |
//! | `X-Platform` | `Native` (`Steam` when `RunningSteam`) |
//!
//! The page sees a script object `AnarchyOnline` (`RegisterJSObject`): `AcceptLanguage` (the locale), `IsInGame` (true) and the
//! callback `OpenMarketSendWindow` (`SlotOpenMarketSendWindow` 0x1010fa77: the deposit window), which comes back here as a
//! message ([`Browser::take_events`]).

use crate::theme::Palette;

/// Which pages a window shows (`BrowserMode_e`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 1: the item store (`itemshop_window`).
    ItemStore,
    /// 2: the market.
    Market,
    /// 3: customer service (`petition_window`).
    Petition,
    /// 4: the daily rewards (`dailylogin_window`).
    DailyRewards,
}

impl Mode {
    /// The window's title (`Initialize`: "Market").
    pub fn title(self) -> &'static str {
        match self {
            Mode::ItemStore => "Item Store",
            Mode::Market => "Market",
            Mode::Petition => "Customer Service",
            Mode::DailyRewards => "Daily Login Rewards",
        }
    }

    /// `GetHomeURL`.
    pub fn home(self) -> &'static str {
        match self {
            Mode::ItemStore => "http://aoshop.funcom.com/shop/",
            Mode::Market => "http://aomarket.funcom.com/market/",
            Mode::Petition => "http://aopetition.funcom.com/",
            Mode::DailyRewards => "http://dailyrewards.anarchy-online.com/",
        }
    }

    /// The pages the headers go to (`AddHTTPHeaderRule`'s pattern, without its `*`).
    pub fn site(self) -> &'static str {
        match self {
            Mode::ItemStore => "http://aoshop.funcom.com/",
            Mode::Market => "http://aomarket.funcom.com/",
            Mode::Petition => "http://aopetition.funcom.com/",
            Mode::DailyRewards => "http://dailyrewards.anarchy-online.com/",
        }
    }
}

/// A page to open, with the headers its site is sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub mode: Mode,
    pub headers: Vec<(String, String)>,
}

/// The game's headers (the table above): `character` and the stats are the character's, `server` the game server's id.
pub fn headers(character: u32, ticket: Option<&mao_net::system::Ticket>, server: u32, stat: &dyn Fn(u32) -> i64) -> Vec<(String, String)> {
    let (cookie1, cookie2) = ticket.map_or((0, 0), |t| t.cookies());
    let (event_server, player) = ticket.and_then(|t| t.account()).unwrap_or((0, 0));
    let u = |v: i64| (v as u32).to_string();
    vec![
        ("X-Anarchy-CharacterID".into(), character.to_string()),
        ("X-Anarchy-PlayerID".into(), player.to_string()),
        ("X-Anarchy-DimensionType".into(), event_server.to_string()),
        ("X-Anarchy-Cookie".into(), format!("{cookie1} {cookie2}")),
        ("X-Anarchy-ServerID".into(), server.to_string()),
        ("X-Anarchy-Appearance".into(), format!("{} {} {} {}", u(stat(59)), u(stat(4)), u(stat(47)), u(stat(64)))),
        ("X-Platform".into(), "Native".into()),
    ]
}

/// The game's headers as the network thread last made them (for the pages the menus open).
static GAME_HEADERS: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

pub fn set_game_headers(headers: Vec<(String, String)>) {
    if let Ok(mut h) = GAME_HEADERS.lock() {
        *h = headers;
    }
}

/// A page of a mode with the game's headers (`BrowserModule_c`'s windows: `itemshop_window`, `petition_window`,
/// `dailylogin_window`).
pub fn request(mode: Mode) -> Request {
    Request { mode, headers: GAME_HEADERS.lock().map(|h| h.clone()).unwrap_or_default() }
}

/// What a page script asks for (the `AnarchyOnline` object's callbacks).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// `OpenMarketSendWindow`.
    OpenMarketSendWindow,
}

/// What the window's buttons ask of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigate {
    Home,
    Back,
    Forward,
}

/// The window: its frame, its buttons and where the page goes (the page itself is the viewer's, [`Page`]).
#[derive(Default)]
pub struct Browser {
    pub open: bool,
    pub request: Option<Request>,
    /// Where the page goes, in screen points, as the window was last drawn (none while it is closed).
    pub area: Option<egui::Rect>,
    pub navigate: Vec<Navigate>,
    /// The page's address and whether it is loading (the original's URL bar and `StatusBar`).
    pub status: String,
    /// A new page was asked for: the old one goes.
    pub fresh: bool,
    events: std::sync::Arc<std::sync::Mutex<Vec<Event>>>,
}

impl Browser {
    /// Whether a mode's page is open.
    pub fn showing(&self, mode: Mode) -> bool {
        self.open && self.request.as_ref().is_some_and(|r| r.mode == mode)
    }

    /// Opens the window on a mode's home page.
    pub fn show_page(&mut self, request: Request) {
        self.request = Some(request);
        self.open = true;
        self.fresh = true;
    }

    /// Where the page's script callbacks go.
    pub fn event_sink(&self) -> std::sync::Arc<std::sync::Mutex<Vec<Event>>> {
        self.events.clone()
    }

    /// The script callbacks since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        self.events.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default()
    }

    /// Draws the window's frame: Home, Back and Forward (`HomeButton`, `BackButton`, `ForwardButton`), the page's room and
    /// the status line.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) {
        self.area = None;
        let Some(mode) = self.request.as_ref().map(|r| r.mode) else { return };
        if !self.open {
            return;
        }
        let mut open = self.open;
        let mut area = None;
        let mut navigate = Vec::new();
        let status = self.status.clone();
        crate::chrome::window(ctx, palette, "Browser", mode.title(), &mut open, |w| w.default_size(egui::vec2(820.0, 620.0)).min_size(egui::vec2(400.0, 300.0)).resizable(true), |ui| {
            ui.horizontal(|ui| {
                for (label, what) in [("Home", Navigate::Home), ("<", Navigate::Back), (">", Navigate::Forward)] {
                    if crate::chrome::button(ui, palette, label, true).clicked() {
                        navigate.push(what);
                    }
                }
                ui.label(egui::RichText::new(&status).small().weak());
            });
            let size = ui.available_size().max(egui::vec2(200.0, 150.0));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            area = Some(rect);
            // (the page is WebView2's, which only Windows has: elsewhere the room says so, with the address to open by hand,
            // though a browser outside the game won't send the site the game's headers)
            #[cfg(not(any(windows, target_os = "macos")))]
            ui.put(rect, egui::Label::new(format!("The in-game web pages need the system's web view (WebView2 on Windows, WebKit on macOS), which this system doesn't have.

The page was {}", mode.home())).wrap());
        });
        self.open = open;
        self.area = area.filter(|_| open);
        self.navigate.extend(navigate);
    }
}

/// The script the page gets before its own: the `AnarchyOnline` object.
/// `BrowserModule_c::GetLocaleName` (GUI.dll 0x1010b794), the page's `AcceptLanguage`: the user's language
/// (`GetLocaleInfoA(LOCALE_USER_DEFAULT, LOCALE_SISO639LANGNAME)`), "-", and the country (`LOCALE_SISO3166CTRYNAME`), as
/// "en-US". This client calls no system function for it (its code is free of `unsafe`): off Windows the same two parts
/// come from `LANG` ("en_US.UTF-8"); on Windows `None`, and the page takes the web view's own `navigator.language`, the
/// system's language and country in the same form.
pub fn locale_name() -> Option<String> {
    if cfg!(windows) {
        return None;
    }
    Some(locale_from_lang(&std::env::var("LANG").unwrap_or_default()))
}

/// `LANG`'s language and country ("en_US.UTF-8" -> "en-US"); "en" when it names none.
fn locale_from_lang(lang: &str) -> String {
    let base = lang.split(['.', '@']).next().unwrap_or("");
    match base.split_once('_') {
        Some((l, c)) if !l.is_empty() => format!("{l}-{c}"),
        _ if !base.is_empty() && base != "C" && base != "POSIX" => base.to_string(),
        _ => "en".to_string(),
    }
}

pub fn page_script(language: Option<&str>) -> String {
    let language = language.map_or_else(|| "navigator.language".to_string(), |l| format!("{l:?}"));
    format!(
        "window.AnarchyOnline = {{ AcceptLanguage: {language}, IsInGame: true, \
         OpenMarketSendWindow: function() {{ window.ipc.postMessage('OpenMarketSendWindow'); }} }};"
    )
}

/// The market's pages were laid out for the original's browser (Awesomium, a WebKit of 2012), which made a text field
/// with a `size` narrower than today's engines do: `size` times the font's average character width plus the difference
/// between its widest character and the average (WebKit's `RenderTextControl`: about 5 and 27 pixels for the pages' 13 px
/// Arial), where today's count `size` times the width of a "0" (7.4). The search page's name field (`size=51`) comes out
/// 390 pixels wide in a table cell that has 340 for it, and the cell's `text-overflow: ellipsis` then draws three dots in
/// the field's place; the quality fields (`size=1`) come out too narrow for a number. This gives every sized text field,
/// also the ones the page makes later, the old width as near as it is known here: the two figures are worked out from
/// Arial's own tables, not measured in the original.
const INPUT_WIDTHS: &str = "(function(){function fix(root){if(!root.querySelectorAll){return;}var l=root.querySelectorAll('input[size]');for(var i=0;i<l.length;i++){var x=l[i],k=(x.getAttribute('type')||'text').toLowerCase();if((k==='text'||k==='password')&&!x.style.width&&x.size>0){var f=parseFloat(getComputedStyle(x).fontSize)||13.33,a=Math.floor(f*0.441),m=Math.round(f*2);x.style.width=(x.size*a+m-a)+'px';}}}document.addEventListener('DOMContentLoaded',function(){fix(document);new MutationObserver(function(list){for(var i=0;i<list.length;i++){for(var j=0;j<list[i].addedNodes.length;j++){var n=list[i].addedNodes[j];if(n.nodeType===1){fix(n.parentNode||n);}}}}).observe(document.documentElement,{childList:true,subtree:true});});})();";

/// With `MAO_BROWSER_TRACE`: the page's errors, what is clicked and what it asks of the `AnarchyOnline` object that
/// is not there, said through the page's message channel.
const TRACE_SCRIPT: &str = "(function(){function t(s){try{window.ipc.postMessage('trace:'+s);}catch(e){}}window.addEventListener('error',function(e){t('error '+e.message+' at '+e.filename+':'+e.lineno);});document.addEventListener('click',function(e){var x=e.target;t('click <'+x.tagName+' id='+x.id+' class='+x.className+'> '+(x.outerHTML||'').slice(0,300));},true);try{window.AnarchyOnline=new Proxy(window.AnarchyOnline,{get:function(o,k){if(!(k in o)){t('AnarchyOnline.'+String(k)+' asked for');}return o[k];}});}catch(e){}var ce=console.error;console.error=function(){t('console.error '+Array.prototype.join.call(arguments,' '));return ce.apply(console,arguments);};window.addEventListener('load',function(){setTimeout(function(){var l=document.querySelectorAll('input[type=text]');for(var i=0;i<l.length&&i<8;i++){var x=l[i],c=x.closest('td'),r=x.getBoundingClientRect(),q=c?c.getBoundingClientRect():null,f=getComputedStyle(x);t('input '+x.name+' size='+x.size+' box '+Math.round(r.left)+'..'+Math.round(r.right)+' ('+Math.round(r.width)+'x'+Math.round(r.height)+') font '+f.fontSize+' '+f.fontFamily+(q?' cell '+Math.round(q.left)+'..'+Math.round(q.right)+' overflow '+getComputedStyle(c).textOverflow:''));}},400);});})();";

/// Who holds the keyboard, said by the page: `focus:in` when it takes it (a click into it), `focus:out` when it loses it,
/// and `focus:done` when a click there left nothing to type into (a button, a link, the page itself), so that the game
/// can take the keyboard back at once. The original drew the page into the game's own window, where a click on a button
/// took nothing from the game; WebView2 is a window of its own, and a click into it took the game window's keyboard
/// focus, which the game then read as being behind another program: no key or click acted (the multi-boxing rule) and
/// the frame rate fell to the background limit for as long as the page was open.
const FOCUS_SCRIPT: &str = "(function(){function p(s){try{window.ipc.postMessage(s);}catch(e){}}window.addEventListener('focus',function(){p('focus:in');});window.addEventListener('blur',function(){p('focus:out');});function typing(){var e=document.activeElement;if(!e){return false;}if(e.isContentEditable){return true;}var t=e.tagName;if(t==='TEXTAREA'||t==='SELECT'||t==='IFRAME'){return true;}if(t==='INPUT'){var k=(e.getAttribute('type')||'text').toLowerCase();return ['button','submit','reset','checkbox','radio','image','range','color','file','hidden'].indexOf(k)<0;}return false;}document.addEventListener('mouseup',function(){setTimeout(function(){if(!typing()){p('focus:done');}},0);},true);})();";

/// The page's hold on the keyboard ([`FOCUS_SCRIPT`]), as its messages say.
#[derive(Default)]
pub struct Keyboard {
    /// The page has the keyboard.
    held: std::sync::atomic::AtomicBool,
    /// The page asks the game to take it back.
    done: std::sync::atomic::AtomicBool,
}

impl Keyboard {
    /// A message from the page: whether it was one of the keyboard's.
    pub fn take(&self, message: &str) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        match message {
            "focus:in" => self.held.store(true, Relaxed),
            "focus:out" => self.held.store(false, Relaxed),
            "focus:done" => self.done.store(true, Relaxed),
            _ => return false,
        }
        true
    }

    pub fn held(&self) -> bool {
        self.held.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Whether the page asked for the keyboard to go back since the last call.
    pub fn take_done(&self) -> bool {
        self.done.swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    /// The keyboard back with the game.
    pub fn let_go(&self) {
        self.held.store(false, std::sync::atomic::Ordering::Relaxed);
        self.done.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The page loads through this protocol: on Windows `aomarket://localhost/<path>` is served as
/// `http://aomarket.localhost/<path>`, and every request to it is passed on to the site with the game's headers
/// ([`forward`]): what Awesomium's header rule does for the original. (WebView2's own request hook is a COM call this
/// client's `unsafe`-free code can't make.)
pub const PROXY_SCHEME: &str = "aomarket";
#[cfg(not(target_os = "macos"))]
pub const PROXY_ORIGIN: &str = "http://aomarket.localhost";
/// (macOS's web view serves the protocol under its own name)
#[cfg(target_os = "macos")]
pub const PROXY_ORIGIN: &str = "aomarket://localhost";

/// The site's address of a request to the proxy (either way WebView2 names it).
pub fn site_url(site: &str, uri: &str) -> String {
    let path = ["http://aomarket.localhost", "aomarket://localhost"].iter().find_map(|p| uri.strip_prefix(p)).unwrap_or(uri);
    format!("{}{}", site.trim_end_matches('/'), if path.is_empty() { "/" } else { path })
}

/// The proxy's address of a page on the site (a link or a redirect to it).
pub fn proxy_url(site: &str, url: &str) -> Option<String> {
    url.strip_prefix(site.trim_end_matches('/')).map(|rest| format!("{PROXY_ORIGIN}{rest}"))
}

/// A page's text with the site's own addresses made the proxy's (also as JSON writes them, `http:\/\/`).
pub fn rewrite_text(site: &str, text: &str) -> String {
    let origin = site.trim_end_matches('/');
    text.replace(origin, PROXY_ORIGIN).replace(&origin.replace('/', "\\/"), &PROXY_ORIGIN.replace('/', "\\/"))
}

/// A page's addresses that name a host and no protocol (`src="//cdnjs.cloudflare.com/x.js"`) given `http:`, the
/// protocol the site's own pages have. Under the proxy's own protocol, as macOS serves it, such an address would be
/// asked of the proxy's protocol at that host, where there is nothing: the daily rewards' page lost a script that way
/// (qtip), its start-up stopped at the first use of it, and the claim button did nothing.
pub fn with_protocols(text: &str) -> String {
    let mut out = text.to_string();
    for before in ["src=\"", "src='", "href=\"", "href='", "url(", "url(\"", "url('"] {
        out = out.replace(&format!("{before}//"), &format!("{before}http://"));
    }
    out
}

/// A cookie the site sets, for the proxy's host: without its `Domain` (the browser would refuse funcom.com's for localhost).
pub fn rewrite_cookie(cookie: &str) -> String {
    cookie.split(';').filter(|part| !part.trim_start().to_ascii_lowercase().starts_with("domain=")).collect::<Vec<_>>().join(";")
}

/// The script that keeps the page's own requests on the proxy: `fetch` and `XMLHttpRequest` to the site's address go to
/// the proxy instead.
pub fn proxy_script(site: &str) -> String {
    let origin = site.trim_end_matches('/');
    format!(
        "(function(){{var R={origin:?},P={PROXY_ORIGIN:?};function f(u){{return (typeof u==='string'&&u.indexOf(R)===0)?P+u.slice(R.length):u;}}\
         if(window.fetch){{var of=window.fetch;window.fetch=function(i,o){{return of.call(this,f(i),o);}};}}\
         var oo=XMLHttpRequest.prototype.open;XMLHttpRequest.prototype.open=function(m,u){{arguments[1]=f(u);return oo.apply(this,arguments);}};}})();"
    )
}

/// An answer's body as it is meant: what came compressed (`Content-Encoding` gzip or deflate, or gzip's first two bytes
/// whatever the header says) opened; anything else, and what does not open, as it came.
pub fn decoded(encoding: &str, bytes: Vec<u8>) -> Vec<u8> {
    use std::io::Read;
    let mut out = Vec::new();
    let opened = if encoding.contains("gzip") || bytes.starts_with(&[0x1f, 0x8b]) {
        flate2::read::MultiGzDecoder::new(&bytes[..]).take(64 << 20).read_to_end(&mut out).is_ok()
    } else if encoding.contains("deflate") {
        // (zlib's wrapping as the standard has it, else the bare stream some servers send)
        flate2::read::ZlibDecoder::new(&bytes[..]).take(64 << 20).read_to_end(&mut out).is_ok() || {
            out.clear();
            flate2::read::DeflateDecoder::new(&bytes[..]).take(64 << 20).read_to_end(&mut out).is_ok()
        }
    } else {
        false
    };
    if opened && !out.is_empty() { out } else { bytes }
}

/// One request to the proxy passed on to the site with the game's headers; the answer with the site's addresses made the
/// proxy's. Runs on its own thread (the protocol answers asynchronously).
#[cfg(any(windows, target_os = "macos"))]
fn forward(site: &str, game_headers: &[(String, String)], jar: &CookieJar, request: wry::http::Request<Vec<u8>>) -> wry::http::Response<Vec<u8>> {
    use std::io::Read;
    let url = site_url(site, &request.uri().to_string());
    // (a site that does not answer is said to be so in seconds, not after the system's own ~21 s connect time-out)
    let agent = ureq::AgentBuilder::new().redirects(0).timeout_connect(std::time::Duration::from_secs(8)).timeout(std::time::Duration::from_secs(30)).build();
    let mut out = agent.request(request.method().as_str(), &url);
    // (what the page sends that the site needs: its cookies, what it posts, what it takes; the addresses made the site's)
    // (macOS: WebKit keeps no cookies for a protocol of the program's own, so the page sends none back and the site
    // forgot the session with every request. They are kept here instead and sent with each request: `CookieJar`.)
    let own_cookies = cfg!(target_os = "macos");
    if own_cookies {
        if let Some(line) = jar.header() {
            out = out.set("cookie", &line);
        }
    }
    for (name, value) in request.headers() {
        let name = name.as_str();
        if name == "cookie" && own_cookies {
            continue;
        }
        if ["cookie", "content-type", "accept", "accept-language", "user-agent", "x-requested-with"].contains(&name) {
            if let Ok(v) = value.to_str() {
                out = out.set(name, v);
            }
        } else if name == "referer" {
            if let Ok(v) = value.to_str() {
                out = out.set(name, &site_url(site, v));
            }
        }
    }
    for (name, value) in game_headers {
        out = out.set(name, value);
    }
    let method = request.method().as_str().to_string();
    let body = request.into_body();
    let sent = body.len();
    // (a POST with nothing in it still says how long it is: the daily rewards' claim is one, and a server refuses one
    // without its length)
    let answer = if body.is_empty() && !matches!(method.as_str(), "POST" | "PUT" | "PATCH") { out.call() } else { out.send_bytes(&body) };
    let answer = match answer {
        Ok(a) | Err(ureq::Error::Status(_, a)) => a,
        Err(e) => {
            let text = format!("<html><body style='font-family:sans-serif'><h3>The market could not be reached</h3><p>{e}</p></body></html>");
            return wry::http::Response::builder().status(502).header("Content-Type", "text/html").body(text.into_bytes()).unwrap_or_default();
        }
    };
    let mut response = wry::http::Response::builder().status(answer.status());
    let kind = answer.content_type().to_ascii_lowercase();
    for name in answer.headers_names() {
        let lower = name.to_ascii_lowercase();
        if ["content-length", "transfer-encoding", "connection", "content-encoding"].contains(&lower.as_str()) {
            continue;
        }
        for value in answer.all(&name) {
            if lower == "set-cookie" && own_cookies {
                jar.take(value);
            }
            let value = match lower.as_str() {
                "set-cookie" => rewrite_cookie(value),
                "location" => proxy_url(site, value).unwrap_or_else(|| value.to_string()),
                _ => value.to_string(),
            };
            response = response.header(name.as_str(), value);
        }
    }
    let mut bytes = Vec::new();
    let status = answer.status();
    let encoding = answer.header("content-encoding").unwrap_or("").to_ascii_lowercase();
    let _ = answer.into_reader().take(64 << 20).read_to_end(&mut bytes);
    // (the answer's `Content-Encoding` is not passed on, so what came compressed is opened here: the item store's list
    // of items comes gzipped whether asked so or not, and reached the page as it came, where no script could read it)
    let bytes_in = bytes.len();
    let mut bytes = decoded(&encoding, bytes);
    if bytes.len() != bytes_in && std::env::var_os("MAO_BROWSER_TRACE").is_some() {
        eprintln!("browser: {encoding:?} opened, {bytes_in} to {} bytes", bytes.len());
    }
    // (`MAO_BROWSER_TRACE=<folder>`: every request said on the error output, and what came back kept in the folder)
    if let Some(folder) = std::env::var_os("MAO_BROWSER_TRACE") {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        eprintln!("browser {n}: {method} {url} -> {status} {kind} {} bytes, sent {sent} bytes", bytes.len());
        let name: String = url.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '_' }).collect();
        let _ = std::fs::create_dir_all(&folder);
        let _ = std::fs::write(std::path::Path::new(&folder).join(format!("{n:03}-{}", &name[name.len().saturating_sub(80)..])), &bytes);
    }
    if kind.starts_with("text/") || kind.contains("javascript") || kind.contains("json") {
        let mut text = rewrite_text(site, &String::from_utf8_lossy(&bytes));
        if !PROXY_ORIGIN.starts_with("http") && (kind.starts_with("text/html") || kind.starts_with("text/css")) {
            text = with_protocols(&text);
        }
        bytes = text.into_bytes();
    }
    response.body(bytes).unwrap_or_default()
}

/// The page: a WebView2 child of the game window, its site reached through the proxy.
#[cfg(any(windows, target_os = "macos"))]
pub struct Page {
    view: wry::WebView,
    _context: wry::WebContext,
    bounds: (i32, i32, u32, u32),
    mode: Mode,
    /// What the page was opened with: a request for the same is shown again rather than opened anew.
    pub request: Request,
    /// Put away while its window is closed: the page is kept, not dropped, so the site's session lives on (dropping the
    /// last page ends WebView2's browser and its session cookies with it, and the site then refuses the game's ticket a
    /// second time: "403 Invalid session").
    hidden: bool,
    /// Pages of the site the page went to directly (a link with its full address), to load through the proxy instead.
    redirected: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    /// With `MAO_BROWSER_TRACE` and `MAO_BROWSER_EVAL=<script>`: when the page was opened, the script run on it ten
    /// seconds later, once (a test's way to press something on the page without knowing where it is on the screen).
    trial: Option<std::time::Instant>,
    /// `MAO_BROWSER_FOCUS=<seconds>`, a test hook: when the page takes the keyboard as a click into it gives it, and
    /// the time it was opened (a test's click into the page without touching the mouse).
    focus_trial: Option<(std::time::Instant, f32)>,
    /// Whether the page holds the keyboard ([`FOCUS_SCRIPT`]).
    keyboard: std::sync::Arc<Keyboard>,
}

/// The site's cookies, kept by the proxy for a page (where the web view keeps none for the proxy's protocol: macOS).
#[derive(Default)]
pub struct CookieJar(std::sync::Mutex<Vec<(String, String)>>);

impl CookieJar {
    /// A `Set-Cookie` line taken in: the cookie kept under its name, or dropped when the site takes it back (an empty
    /// value, or `Max-Age=0`).
    pub fn take(&self, set_cookie: &str) {
        let mut parts = set_cookie.split(';');
        let Some((name, value)) = parts.next().and_then(|first| first.split_once('=')) else { return };
        let (name, value) = (name.trim().to_string(), value.trim().to_string());
        let gone = value.is_empty() || parts.any(|p| p.trim().to_ascii_lowercase().replace(' ', "") == "max-age=0");
        if let Ok(mut cookies) = self.0.lock() {
            cookies.retain(|(n, _)| *n != name);
            if !gone && !name.is_empty() {
                cookies.push((name, value));
            }
        }
    }

    /// The `Cookie` line for a request, when there is any cookie.
    pub fn header(&self) -> Option<String> {
        let cookies = self.0.lock().ok()?;
        (!cookies.is_empty()).then(|| cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; "))
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl Page {
    /// Opens a request's home page over `window` at `bounds` (physical pixels: x, y, width, height). The page's data (its
    /// cookies and cache) are kept in `data` (the original's `/Browser` folder).
    pub fn open(window: &winit::window::Window, request: &Request, bounds: (i32, i32, u32, u32), data: std::path::PathBuf, events: std::sync::Arc<std::sync::Mutex<Vec<Event>>>) -> Result<Page, String> {
        let mut context = wry::WebContext::new(Some(data));
        let site = request.mode.site().to_string();
        let redirected: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let (proxy_site, game_headers) = (site.clone(), std::sync::Arc::new(request.headers.clone()));
        let (nav_site, nav_queue) = (site.clone(), redirected.clone());
        let jar: std::sync::Arc<CookieJar> = Default::default();
        let keyboard: std::sync::Arc<Keyboard> = Default::default();
        let page_keyboard = keyboard.clone();
        let home = proxy_url(&site, request.mode.home()).unwrap_or_else(|| request.mode.home().to_string());
        let view = wry::WebViewBuilder::new_with_web_context(&mut context)
            // (nothing of an earlier page is kept: the original clears the cookies when it sets its browser up,
            // `awe_webcore_clear_cookies` in GUI.dll's `Reinitialize` 0x1010bbd7. The market answers "403 Invalid session"
            // to a cookie of an earlier game session.)
            .with_incognito(true)
            // (the keyboard stays with the game when a page opens: WebView2 takes it by default, and a page left open
            // then swallowed every key until it was shut; a click into the page gives it the keyboard)
            .with_focused(false)
            .with_bounds(rect(bounds))
            .with_initialization_script(page_script(locale_name().as_deref()))
            .with_initialization_script(if matches!(request.mode, Mode::Market) { INPUT_WIDTHS } else { "" })
            .with_initialization_script(proxy_script(&site))
            .with_initialization_script(FOCUS_SCRIPT)
            .with_initialization_script(if std::env::var_os("MAO_BROWSER_TRACE").is_some() { TRACE_SCRIPT } else { "" })
            .with_asynchronous_custom_protocol(PROXY_SCHEME.into(), move |_, request, responder| {
                let (site, headers, jar) = (proxy_site.clone(), game_headers.clone(), jar.clone());
                std::thread::spawn(move || responder.respond(forward(&site, &headers, &jar, request)));
            })
            .with_navigation_handler(move |url| match proxy_url(&nav_site, &url) {
                Some(proxied) => {
                    if let Ok(mut q) = nav_queue.lock() {
                        q.push(proxied);
                    }
                    false
                }
                None => true,
            })
            .with_ipc_handler(move |message: wry::http::Request<String>| {
                if let Some(line) = message.body().strip_prefix("trace:") {
                    eprintln!("browser page: {line}");
                }
                if page_keyboard.take(message.body()) && std::env::var_os("MAO_BROWSER_TRACE").is_some() {
                    eprintln!("browser page: {}", message.body());
                }
                if message.body() == "OpenMarketSendWindow" {
                    if let Ok(mut e) = events.lock() {
                        e.push(Event::OpenMarketSendWindow);
                    }
                }
            })
            // (a line to read while the site answers: WebView2 shows nothing until the first page arrives)
            .with_html(loading_page(request.mode, &home))
            .build_as_child(window)
            .map_err(|e| e.to_string())?;
        Ok(Page { view, _context: context, bounds, mode: request.mode, request: request.clone(), hidden: false, redirected, trial: std::env::var_os("MAO_BROWSER_TRACE").and(std::env::var_os("MAO_BROWSER_EVAL")).map(|_| std::time::Instant::now()), focus_trial: crate::test_hooks::var("MAO_BROWSER_FOCUS").and_then(|s| s.trim().parse().ok()).map(|s| (std::time::Instant::now(), s)), keyboard })
    }

    /// The window closed: the page hidden and the keyboard given back to the game window (a dropped or hidden page that
    /// kept the focus leaves every key press to a window that rings the error bell).
    pub fn hide(&mut self) {
        if !self.hidden {
            self.hidden = true;
            self.keyboard.let_go();
            let _ = self.view.focus_parent();
            let _ = self.view.set_visible(false);
        }
    }

    /// Whether the page is one whose window, when it goes, asks the server for what was claimed: the daily rewards'
    /// (`~BrowserWindow_c` 0x1010fcc1, mode 4), while it shows.
    pub fn claims_on_close(&self) -> bool {
        !self.hidden && self.mode == Mode::DailyRewards
    }

    /// The window opened again for the same request: the page shown at its home page.
    pub fn reopen(&mut self) {
        self.hidden = false;
        let _ = self.view.set_visible(true);
        self.navigate(Navigate::Home);
    }

    /// Moves the page to `bounds` when it is elsewhere, and loads what was sent to the site directly through the proxy.
    pub fn place(&mut self, bounds: (i32, i32, u32, u32)) {
        if self.hidden {
            self.hidden = false;
            let _ = self.view.set_visible(true);
        }
        if self.bounds != bounds {
            self.bounds = bounds;
            let _ = self.view.set_bounds(rect(bounds));
        }
        if self.trial.is_some_and(|t| t.elapsed().as_secs() >= 10) {
            self.trial = None;
            let _ = self.view.evaluate_script(&std::env::var("MAO_BROWSER_EVAL").unwrap_or_default());
        }
        if self.focus_trial.is_some_and(|(at, s)| at.elapsed().as_secs_f32() >= s) {
            self.focus_trial = None;
            eprintln!("browser: the page given the keyboard (MAO_BROWSER_FOCUS)");
            let _ = self.view.focus();
        }
        // (a click on the page that left nothing to type into: the keyboard back with the game)
        if self.keyboard.take_done() && self.keyboard.held() {
            self.give_keyboard_back();
        }
        let pending = self.redirected.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        if let Some(url) = pending.last() {
            let _ = self.view.load_url(url);
        }
    }

    /// Whether the page holds the keyboard: the game window has lost its focus to the page, not to another program, and
    /// is still the one in front.
    pub fn has_keyboard(&self) -> bool {
        !self.hidden && self.keyboard.held()
    }

    /// The keyboard back with the game window (a click on the game beside the page, or on a button of the page).
    pub fn give_keyboard_back(&mut self) {
        self.keyboard.let_go();
        let _ = self.view.focus_parent();
    }

    pub fn navigate(&self, what: Navigate) {
        let home = proxy_url(self.mode.site(), self.mode.home()).unwrap_or_default();
        let _ = match what {
            Navigate::Home => self.view.load_url(&home),
            Navigate::Back => self.view.evaluate_script("history.back()"),
            Navigate::Forward => self.view.evaluate_script("history.forward()"),
        };
    }

    /// The page's address (the site's).
    pub fn url(&self) -> String {
        self.view.url().map(|u| site_url(self.mode.site(), &u)).unwrap_or_default()
    }
}

/// The page shown at once: the window's title and "Loading...", then the site's home page in its place.
pub fn loading_page(mode: Mode, home: &str) -> String {
    format!(
        "<html><body style='font-family:sans-serif;color:#888;background:#fff'><h3>{}</h3><p>Loading {home}...</p>         <script>location.replace({home:?});</script></body></html>",
        mode.title()
    )
}

#[cfg(any(windows, target_os = "macos"))]
fn rect((x, y, w, h): (i32, i32, u32, u32)) -> wry::Rect {
    wry::Rect { position: wry::dpi::PhysicalPosition::new(x, y).into(), size: wry::dpi::PhysicalSize::new(w.max(1), h.max(1)).into() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_locale_name_is_language_dash_country() {
        assert_eq!(super::locale_from_lang("en_US.UTF-8"), "en-US");
        assert_eq!(super::locale_from_lang("de_DE@euro"), "de-DE");
        assert_eq!((super::locale_from_lang("C"), super::locale_from_lang("")), ("en".to_string(), "en".to_string()));
    }

    use super::*;

    #[test]
    fn the_headers_are_the_originals() {
        // (a ticket: id, address, port, the key's two cookies, then the event server type and the player id)
        let ticket = mao_net::system::Ticket { id: 7, address: [1, 2, 3, 4], port: 7501, key: [0, 0, 1, 0, 0, 0, 0, 2], rest: vec![0, 0, 0, 0, 0, 0, 0x30, 0x39] };
        let h = headers(1234, Some(&ticket), 3000, &|s| match s {
            59 => 1,
            4 => 2,
            47 => 3,
            64 => 4,
            _ => 0,
        });
        let get = |n: &str| h.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
        assert_eq!(get("X-Anarchy-CharacterID"), Some("1234"));
        assert_eq!(get("X-Anarchy-PlayerID"), Some("12345"));
        assert_eq!(get("X-Anarchy-DimensionType"), Some("0"));
        assert_eq!(get("X-Anarchy-Cookie"), Some("256 2"));
        assert_eq!(get("X-Anarchy-ServerID"), Some("3000"));
        assert_eq!(get("X-Anarchy-Appearance"), Some("1 2 3 4"));
        assert_eq!(get("X-Platform"), Some("Native"));
        assert!(page_script(Some("en")).contains("OpenMarketSendWindow"));
        assert!(page_script(Some("de-DE")).contains("AcceptLanguage: \"de-DE\""));
        assert!(page_script(None).contains("AcceptLanguage: navigator.language"));
        // (the market's text fields: only the sized ones without a width of their own, also those added later)
        assert!(INPUT_WIDTHS.contains("input[size]") && INPUT_WIDTHS.contains("!x.style.width") && INPUT_WIDTHS.contains("MutationObserver"));
    }

    #[test]
    fn the_page_says_who_holds_the_keyboard() {
        let k = Keyboard::default();
        assert!(!k.held() && !k.take_done());
        assert!(k.take("focus:in") && k.held());
        // (a click on a button: the page asks once for the keyboard to go back)
        assert!(k.take("focus:done") && k.take_done() && !k.take_done());
        assert!(k.take("focus:out") && !k.held());
        assert!(!k.take("OpenMarketSendWindow") && !k.take("trace:click"));
        k.take("focus:in");
        k.take("focus:done");
        k.let_go();
        assert!(!k.held() && !k.take_done());
        // (the script tells a typing field from a button, and is given to every page)
        assert!(FOCUS_SCRIPT.contains("focus:done") && FOCUS_SCRIPT.contains("TEXTAREA") && FOCUS_SCRIPT.contains("'submit'"));
    }

    #[test]
    fn a_compressed_answer_is_opened() {
        use std::io::Write;
        let text = br#"{"pools":{"convenience":[1,2,3]}}"#;
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(text).unwrap();
        let gz = gz.finish().unwrap();
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(text).unwrap();
        let z = z.finish().unwrap();
        // (by its header, by its first bytes without one, deflate by its header; plain bytes and a broken stream stay)
        assert_eq!(decoded("gzip", gz.clone()), text);
        assert_eq!(decoded("", gz.clone()), text);
        assert_eq!(decoded("deflate", z), text);
        assert_eq!(decoded("", text.to_vec()), text);
        assert_eq!(decoded("gzip", b"not compressed".to_vec()), b"not compressed");
    }

    #[test]
    fn the_loading_page_goes_on_to_the_home_page() {
        let page = loading_page(Mode::Market, &format!("{PROXY_ORIGIN}/market/"));
        assert!(page.contains("<h3>Market</h3>") && page.contains(&format!("location.replace(\"{PROXY_ORIGIN}/market/\")")));
    }

    #[test]
    fn the_proxy_maps_the_sites_addresses() {
        let site = Mode::Market.site();
        assert_eq!(site_url(site, "http://aomarket.localhost/market/?q=1"), "http://aomarket.funcom.com/market/?q=1");
        assert_eq!(site_url(site, "aomarket://localhost/market/"), "http://aomarket.funcom.com/market/");
        assert_eq!(proxy_url(site, "http://aomarket.funcom.com/market/x").as_deref(), Some(format!("{PROXY_ORIGIN}/market/x").as_str()));
        assert_eq!(proxy_url(site, "http://example.com/"), None);
        assert_eq!(rewrite_text(site, "<a href=\"http://aomarket.funcom.com/a\">"), format!("<a href=\"{PROXY_ORIGIN}/a\">"));
        assert_eq!(rewrite_text(site, r#"{"u":"http:\/\/aomarket.funcom.com\/b"}"#), format!(r#"{{"u":"{}\/b"}}"#, PROXY_ORIGIN.replace('/', "\\/")));
        assert_eq!(rewrite_cookie("sid=1; Domain=.funcom.com; Path=/"), "sid=1; Path=/");
        assert_eq!(with_protocols(r#"<script src="//cdn.example/x.js"></script><a href='//a.example/'>, url(//b.example/i.png) src="/local.js""#), r#"<script src="http://cdn.example/x.js"></script><a href='http://a.example/'>, url(http://b.example/i.png) src="/local.js""#);
        let jar = CookieJar::default();
        assert_eq!(jar.header(), None);
        jar.take("sid=1; Domain=.funcom.com; Path=/");
        jar.take("lang=en");
        jar.take("sid=2; HttpOnly");
        assert_eq!(jar.header().as_deref(), Some("lang=en; sid=2"));
        jar.take("lang=; Max-Age=0");
        assert_eq!(jar.header().as_deref(), Some("sid=2"));
    }
}

/// `mao-client web store|market`: a window with nothing but the page (no game, so the headers are zeros), to see the page
/// and its proxy work.
#[cfg(any(windows, target_os = "macos"))]
pub fn test_window(mode: Mode) -> Result<(), String> {
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};

    struct App {
        mode: Mode,
        window: Option<Window>,
        page: Option<Page>,
    }
    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            let window = event_loop.create_window(Window::default_attributes().with_title(self.mode.title()).with_window_icon(crate::icon::window_icon()).with_inner_size(winit::dpi::PhysicalSize::new(1024, 768))).expect("a window");
            let size = window.inner_size();
            let request = Request { mode: self.mode, headers: headers(0, None, 0, &|_| 0) };
            let data = std::env::temp_dir().join("mao-browser-test");
            match Page::open(&window, &request, (0, 0, size.width, size.height), data, Default::default()) {
                Ok(page) => self.page = Some(page),
                Err(e) => {
                    eprintln!("the page could not be opened: {e}");
                    event_loop.exit();
                }
            }
            self.window = Some(window);
        }
        fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::Resized(size) => {
                    if let Some(page) = self.page.as_mut() {
                        page.place((0, 0, size.width, size.height));
                    }
                }
                _ => {}
            }
        }
        fn about_to_wait(&mut self, _: &ActiveEventLoop) {
            if let (Some(page), Some(window)) = (self.page.as_mut(), self.window.as_ref()) {
                let size = window.inner_size();
                page.place((0, 0, size.width, size.height));
            }
        }
    }
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(winit::event_loop::ControlFlow::wait_duration(std::time::Duration::from_millis(100)));
    event_loop.run_app(&mut App { mode, window: None, page: None }).map_err(|e| e.to_string())
}
