use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::domain::theme_models::WallpaperFitStyle;
use crate::domain::WinThemeError;
use crate::services::system_theme_service::{expand_windows_env_vars, validate_safe_file_path};

use super::wallpaper_preview::{classify_wallpaper_media, WallpaperMediaKind};

const STREAM_CHUNK_BYTES: usize = 65_536;

/// Shared playback state polled by the detached live wallpaper worker window.
#[derive(Debug, Clone)]
pub struct LivePlayerState {
    pub active: bool,
    pub paused: bool,
    pub media_url: String,
    pub kind: String,
    pub fit: String,
    pub revision: u64,
}

impl Default for LivePlayerState {
    fn default() -> Self {
        Self {
            active: false,
            paused: false,
            media_url: String::new(),
            kind: "video".to_string(),
            fit: "fit".to_string(),
            revision: 0,
        }
    }
}

/// Localhost loopback HTTP server with Byte-Range (`206`) support for streaming animated & video wallpapers.
pub struct LocalMediaServer {
    port: u16,
    files: Arc<Mutex<HashMap<String, PathBuf>>>,
    state: Arc<Mutex<LivePlayerState>>,
}

impl LocalMediaServer {
    /// Binds an ephemeral `127.0.0.1` TCP listener and starts the background accept loop.
    pub fn start() -> Result<Arc<Self>, WinThemeError> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let files: Arc<Mutex<HashMap<String, PathBuf>>> = Arc::new(Mutex::new(HashMap::new()));
        let state: Arc<Mutex<LivePlayerState>> = Arc::new(Mutex::new(LivePlayerState::default()));

        let files_ref = Arc::clone(&files);
        let state_ref = Arc::clone(&state);

        std::thread::Builder::new()
            .name("wintheme-media-server".to_string())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let map = Arc::clone(&files_ref);
                    let st = Arc::clone(&state_ref);
                    let _ = std::thread::Builder::new()
                        .name("wintheme-media-conn".to_string())
                        .spawn(move || {
                            let _ = handle_http_client(stream, &map, &st);
                        });
                }
            })?;

        Ok(Arc::new(Self { port, files, state }))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn player_root_url(&self) -> String {
        format!("http://127.0.0.1:{}/player", self.port)
    }

    /// Updates active media metadata so the live wallpaper worker crossfades seamlessly.
    pub fn set_active_media(
        &self,
        media_url: &str,
        kind: WallpaperMediaKind,
        fit: WallpaperFitStyle,
    ) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        guard.active = true;
        guard.paused = false;
        guard.media_url = media_url.to_string();
        guard.kind = kind_to_str(kind).to_string();
        guard.fit = fit_to_str(fit).to_string();
        guard.revision = guard.revision.saturating_add(1);
    }

    /// Pauses or resumes video playback in the active desktop wallpaper layer.
    pub fn set_paused(&self, paused: bool) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if guard.paused != paused {
            guard.paused = paused;
            guard.revision = guard.revision.saturating_add(1);
        }
    }

    /// Marks the live wallpaper state inactive when switching back to a static image.
    pub fn set_inactive(&self) {
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        guard.active = false;
        guard.paused = false;
        guard.media_url.clear();
        guard.revision = guard.revision.saturating_add(1);
    }

    /// Registers a validated media path and returns its loopback HTTP URL.
    pub fn register_media_file(&self, raw_path: &str) -> Result<Option<String>, WinThemeError> {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let expanded = expand_windows_env_vars(trimmed);
        if expanded.is_empty() {
            return Ok(None);
        }
        let safe_path = validate_safe_file_path(Path::new(&expanded))?;
        let Some((_, _)) = classify_wallpaper_media(&safe_path) else {
            return Ok(None);
        };
        if !safe_path.is_file() {
            return Ok(None);
        }

        let ext = safe_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("bin")
            .to_ascii_lowercase();
        let token = format!("{:016x}.{ext}", fnv1a_64_lower(&expanded));

        let mut guard = self
            .files
            .lock()
            .map_err(|_| WinThemeError::Win32("media server lock poisoned".to_string()))?;
        guard.insert(token.clone(), safe_path);

        Ok(Some(format!("http://127.0.0.1:{}/media/{token}", self.port)))
    }

    /// Builds the fullscreen HTML5 player URL hosted on the same loopback origin.
    pub fn build_player_url(
        &self,
        media_url: &str,
        kind: WallpaperMediaKind,
        fit: WallpaperFitStyle,
    ) -> String {
        let kind_str = kind_to_str(kind);
        let fit_str = fit_to_str(fit);
        format!(
            "http://127.0.0.1:{}/player?url={}&kind={kind_str}&fit={fit_str}",
            self.port,
            percent_encode(media_url)
        )
    }
}

fn kind_to_str(kind: WallpaperMediaKind) -> &'static str {
    if matches!(kind, WallpaperMediaKind::Video) {
        "video"
    } else {
        "image"
    }
}

fn fit_to_str(fit: WallpaperFitStyle) -> &'static str {
    match fit {
        WallpaperFitStyle::Fill => "fill",
        WallpaperFitStyle::Fit => "fit",
        WallpaperFitStyle::Stretch => "stretch",
        WallpaperFitStyle::Tile => "tile",
        WallpaperFitStyle::Center => "center",
        WallpaperFitStyle::Span => "span",
    }
}

fn handle_http_client(
    mut stream: TcpStream,
    files: &Arc<Mutex<HashMap<String, PathBuf>>>,
    state: &Arc<Mutex<LivePlayerState>>,
) -> std::io::Result<()> {
    let cloned = stream.try_clone()?;
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(val.trim().to_string());
            }
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        return write_status_text(&mut stream, "405 Method Not Allowed", "Method Not Allowed");
    }

    if target.starts_with("/state") {
        return serve_state_json(&mut stream, state, method == "HEAD");
    }
    if target.starts_with("/player") {
        return serve_player_html(&mut stream, method == "HEAD");
    }
    let Some(raw_token) = target.strip_prefix("/media/") else {
        return write_status_text(&mut stream, "404 Not Found", "Not Found");
    };
    let token = raw_token.split('?').next().unwrap_or(raw_token);
    serve_media_token(&mut stream, files, token, range_header.as_deref(), method == "HEAD")
}

fn serve_state_json(
    stream: &mut TcpStream,
    state: &Arc<Mutex<LivePlayerState>>,
    head_only: bool,
) -> std::io::Result<()> {
    let snapshot = state.lock().map(|g| g.clone()).unwrap_or_default();
    let body = format!(
        r#"{{"active":{},"paused":{},"url":"{}","kind":"{}","fit":"{}","revision":{}}}"#,
        snapshot.active,
        snapshot.paused,
        escape_json_str(&snapshot.media_url),
        escape_json_str(&snapshot.kind),
        escape_json_str(&snapshot.fit),
        snapshot.revision
    );
    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    if !head_only {
        stream.write_all(body.as_bytes())?;
    }
    Ok(())
}

fn serve_player_html(stream: &mut TcpStream, head_only: bool) -> std::io::Result<()> {
    const HTML_BODY: &[u8] = br#"<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:#000}.stage{position:fixed;inset:0;width:100vw;height:100vh;opacity:0;transition:opacity 0.55s cubic-bezier(0.22,1,0.36,1);transform:translateZ(0);pointer-events:none}.stage.active{opacity:1;z-index:2}.stage.prev{opacity:0;z-index:1}.stage video,.stage img{width:100%;height:100%;display:block;pointer-events:none}</style></head><body><div id="stage-a" class="stage"></div><div id="stage-b" class="stage"></div><script>
const p=new URLSearchParams(location.search);
const fitMap={fill:'cover',fit:'contain',stretch:'fill',center:'none',tile:'cover',span:'cover'};
const stages=[document.getElementById('stage-a'),document.getElementById('stage-b')];
let activeIdx=0,curUrl='',curFit='fit',curKind='video',lastPaused=false,failCount=0;
function applyPause(paused){
  lastPaused=!!paused;
  stages.forEach(s=>{const v=s.querySelector('video');if(!v)return;if(lastPaused){v.pause();}else{v.play().catch(()=>{});}});
}
function crossfade(url,kind,fit){
  if(!url)return;
  if(url===curUrl&&kind===curKind&&fit===curFit)return;
  curUrl=url;curKind=kind||'video';curFit=fit||'fit';
  const nextIdx=1-activeIdx,prevEl=stages[activeIdx],nextEl=stages[nextIdx];
  nextEl.innerHTML='';
  const media=document.createElement(curKind==='video'?'video':'img');
  media.style.objectFit=fitMap[curFit]||'contain';
  if(curKind==='video'){media.autoplay=true;media.loop=true;media.muted=true;media.playsInline=true;}
  const reveal=()=>{
    prevEl.className='stage prev';
    nextEl.className='stage active';
    activeIdx=nextIdx;
    setTimeout(()=>{if(prevEl!==stages[activeIdx])prevEl.innerHTML='';},650);
  };
  media.addEventListener(curKind==='video'?'loadeddata':'load',reveal,{once:true});
  media.src=curUrl;
  nextEl.appendChild(media);
  if(curKind==='video'&&!lastPaused){media.play().catch(()=>{});}
  setTimeout(()=>{if(stages[activeIdx]!==nextEl&&nextEl.firstChild===media)reveal();},450);
}
async function pollState(){
  try{
    const r=await fetch('/state',{cache:'no-store'});
    if(!r.ok)throw new Error('bad status');
    const s=await r.json();
    failCount=0;
    if(!s.active){window.close();return;}
    if(s.url){crossfade(s.url,s.kind,s.fit);}
    applyPause(s.paused);
  }catch(_){
    failCount++;
    if(failCount>=4){window.close();}
  }
}
if(p.get('url')){crossfade(p.get('url'),p.get('kind')||'video',p.get('fit')||'fit');}
setInterval(pollState,350);
pollState();
</script></body></html>"#;

    let headers = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        HTML_BODY.len()
    );
    stream.write_all(headers.as_bytes())?;
    if !head_only {
        stream.write_all(HTML_BODY)?;
    }
    Ok(())
}

fn serve_media_token(
    stream: &mut TcpStream,
    files: &Arc<Mutex<HashMap<String, PathBuf>>>,
    token: &str,
    range_header: Option<&str>,
    head_only: bool,
) -> std::io::Result<()> {
    let path_opt = files.lock().ok().and_then(|g| g.get(token).cloned());
    let Some(path) = path_opt else {
        return write_status_text(stream, "404 Not Found", "Media token not found");
    };
    let Some((_, mime)) = classify_wallpaper_media(&path) else {
        return write_status_text(stream, "415 Unsupported Media Type", "Unsupported format");
    };

    let mut file = std::fs::File::open(&path)?;
    let total_len = file.metadata()?.len();
    if total_len == 0 {
        return write_status_text(stream, "404 Not Found", "Empty media file");
    }

    if let Some(range_val) = range_header {
        let Some((start, end)) = parse_byte_range(range_val, total_len) else {
            let err_hdr = format!(
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total_len}\r\nConnection: close\r\n\r\n"
            );
            return stream.write_all(err_hdr.as_bytes());
        };
        let chunk_len = end - start + 1;
        let hdr = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{total_len}\r\nContent-Length: {chunk_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
        );
        stream.write_all(hdr.as_bytes())?;
        if !head_only {
            file.seek(SeekFrom::Start(start))?;
            stream_exact_bytes(&mut file, stream, chunk_len)?;
        }
        return Ok(());
    }

    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\nContent-Length: {total_len}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(hdr.as_bytes())?;
    if !head_only {
        stream_exact_bytes(&mut file, stream, total_len)?;
    }
    Ok(())
}

/// Parses HTTP `Range: bytes=start-end` into inclusive `(start, end)` bounds.
pub fn parse_byte_range(header: &str, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    let body = header.trim().strip_prefix("bytes=")?;
    let first_spec = body.split(',').next()?.trim();
    let (raw_start, raw_end) = first_spec.split_once('-')?;

    if raw_start.is_empty() {
        let suffix = raw_end.trim().parse::<u64>().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        return Some((start, total_len - 1));
    }

    let start = raw_start.trim().parse::<u64>().ok()?;
    if start >= total_len {
        return None;
    }
    let end = if raw_end.trim().is_empty() {
        total_len - 1
    } else {
        raw_end.trim().parse::<u64>().ok()?.min(total_len - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

fn stream_exact_bytes(
    file: &mut std::fs::File,
    stream: &mut TcpStream,
    mut remaining: u64,
) -> std::io::Result<()> {
    let mut buf = [0u8; STREAM_CHUNK_BYTES];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let read_n = file.read(&mut buf[..to_read])?;
        if read_n == 0 {
            break;
        }
        stream.write_all(&buf[..read_n])?;
        remaining -= read_n as u64;
    }
    Ok(())
}

fn write_status_text(stream: &mut TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    let res = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(res.as_bytes())
}

fn escape_json_str(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn fnv1a_64_lower(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.to_ascii_lowercase().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
