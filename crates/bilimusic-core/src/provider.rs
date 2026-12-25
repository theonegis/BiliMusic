use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use qrcode::{Color, QrCode};
use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{ACCEPT, COOKIE, REFERER, USER_AGENT};
use reqwest::{StatusCode, redirect};
use serde_json::{Value, json};
use url::{Url, form_urlencoded};

use crate::CoreError;
use crate::auth::{Account, AccountStore, Auth, Cookies, Poll, QR_TTL, phase};
use crate::model::{Track, Video, is_bvid};
use crate::remote_library::{LibrarySession, RemoteItem};

const API: &str = "https://api.bilibili.com";
const PASSPORT: &str = "https://passport.bilibili.com";
const WEB: &str = "https://www.bilibili.com/";
const CLIENT_NAME: &str = "Mozilla/5.0 BiliMusic/0.1";
const MAX_JSON_BYTES: u64 = 4 * 1024 * 1024;
const SIGNING_KEY_TTL: Duration = Duration::from_secs(30 * 60);
const WBI_ORDER: [usize; 32] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13,
];

pub(crate) struct Bilibili {
    client: Client,
    api_client: Client,
    pub auth: Auth,
    signing_key: Mutex<Option<(Instant, String)>>,
}

impl Bilibili {
    pub(crate) fn new(store: Option<Arc<dyn AccountStore>>) -> Result<Self, CoreError> {
        let client = Client::builder()
            .user_agent(CLIENT_NAME)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15))
            .redirect(redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 || !is_bili_link(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|_| CoreError::Network)?;
        let api_client = Client::builder()
            .user_agent(CLIENT_NAME)
            .connect_timeout(Duration::from_secs(6))
            .timeout(Duration::from_secs(15))
            .redirect(redirect::Policy::none())
            .build()
            .map_err(|_| CoreError::Network)?;
        Ok(Self {
            client,
            api_client,
            auth: Auth::new(store),
            signing_key: Mutex::new(None),
        })
    }

    pub(crate) fn account_status(&self) -> Result<Value, CoreError> {
        if let Some((revision, cookies)) = self.auth.credential(true)? {
            match self.profile(&cookies) {
                Ok(Some(account)) => return self.auth.profile(revision, account),
                Ok(None) => self.auth.expire(revision)?,
                Err(_) => {} // A transient profile error leaves the saved session available.
            }
        }
        self.auth.status()
    }

    pub(crate) fn account_start(&self) -> Result<Value, CoreError> {
        let id = self.auth.reserve()?;
        let request = self.passport("/x/passport-login/web/qrcode/generate");
        let response = request.send().map_err(|_| CoreError::Network)?;
        let envelope = read_response(response)?;
        let data = get_data(&envelope)?;
        let key = data["qrcode_key"]
            .as_str()
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 128
                    && value.bytes().all(|b| b.is_ascii_alphanumeric())
            })
            .ok_or(CoreError::Source("哔哩哔哩未返回有效扫码授权"))?;
        let login_url = data["url"].as_str().unwrap_or_default();
        let qr = qr_matrix(login_url, key)?;
        self.auth.start(&id, key.to_owned())?;
        Ok(
            json!({"attempt_id":id,"modules":qr,"login_url":login_url,"expires_in":QR_TTL.as_secs()}),
        )
    }

    pub(crate) fn account_poll(&self, id: &str) -> Result<Value, CoreError> {
        let (key, cookies) = match self.auth.begin_poll(id)? {
            Poll::Outcome(value) => return Ok(value),
            Poll::Remote { key, cookies } => (key, cookies),
        };
        let result = self.finish_account_poll(id, &key, cookies);
        if result.is_err() {
            let _ = self.auth.phase(id, "waiting");
        }
        result
    }

    fn finish_account_poll(
        &self,
        id: &str,
        key: &str,
        cookies: Option<Cookies>,
    ) -> Result<Value, CoreError> {
        let cookies = match cookies {
            Some(cookies) => cookies,
            None => {
                let response = self
                    .passport("/x/passport-login/web/qrcode/poll")
                    .query(&[("qrcode_key", key)])
                    .send()
                    .map_err(|_| CoreError::Network)?;
                let headers = response.headers().clone();
                let envelope = read_response(response)?;
                match get_data(&envelope)?["code"].as_i64() {
                    Some(86101) => return self.auth.phase(id, "waiting"),
                    Some(86090) => return self.auth.phase(id, "scanned"),
                    Some(86038 | 86039) => return self.auth.phase(id, "expired"),
                    Some(0) => Cookies::read(&headers)?,
                    _ => return Err(CoreError::Source("哔哩哔哩暂时无法确认扫码结果")),
                }
            }
        };
        if !self.auth.approved(id, &cookies)? {
            return Ok(phase("cancelled"));
        }
        match self.profile(&cookies)? {
            Some(account) => self.auth.complete(id, account, cookies),
            None => self.auth.phase(id, "expired"),
        }
    }

    pub(crate) fn account_logout(&self) -> Result<Value, CoreError> {
        if let Some(cookies) = self.auth.logout()?
            && let Some(csrf) = cookies.csrf()
        {
            // The local session is already gone, even when the device is offline.
            let _ = self
                .api_client
                .post(format!("{PASSPORT}/login/exit/v2"))
                .header(REFERER, WEB)
                .header(COOKIE, cookies.header())
                .timeout(Duration::from_secs(5))
                .form(&[("biliCSRF", csrf), ("gourl", WEB)])
                .send();
        }
        Ok(phase("guest"))
    }

    fn passport(&self, path: &str) -> RequestBuilder {
        self.api_client
            .get(format!("{PASSPORT}{path}"))
            .header(ACCEPT, "application/json")
            .header(REFERER, WEB)
    }

    fn profile(&self, cookies: &Cookies) -> Result<Option<Account>, CoreError> {
        let response = self
            .api_client
            .get(format!("{API}/x/web-interface/nav"))
            .header(ACCEPT, "application/json")
            .header(REFERER, WEB)
            .header(COOKIE, cookies.header())
            .send()
            .map_err(|_| CoreError::Network)?;
        let envelope = read_response(response)?;
        if envelope["code"].as_i64() == Some(-101) {
            return Ok(None);
        }
        let data = get_data(&envelope)?;
        if data["isLogin"].as_bool() == Some(false) {
            return Ok(None);
        }
        let uid = data["mid"]
            .as_u64()
            .filter(|&uid| uid > 0 && cookies.matches_account(uid))
            .ok_or(CoreError::Source("哔哩哔哩返回的账号资料不完整"))?;
        let name: String = data["uname"]
            .as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .take(80)
            .collect();
        Ok(Some(Account {
            uid,
            name: if name.is_empty() {
                format!("哔哩哔哩用户 {uid}")
            } else {
                name
            },
        }))
    }

    pub(crate) fn search(&self, query: &str, page: u32) -> Result<Value, CoreError> {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 160 || !(1..=50).contains(&page) {
            return Err(CoreError::Invalid("请输入 1 到 160 个字符的关键词"));
        }
        let key = self.signing_key()?;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| CoreError::Source("请检查系统日期和时间"))?
            .as_secs();
        let query = signed_query(query, page, timestamp, &key);
        let url = format!("{API}/x/web-interface/wbi/search/type?{query}");
        let envelope = self.send_api(self.api_client.get(url))?;
        let data = get_data(&envelope)?;
        let videos: Vec<Video> = data
            .get("result")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(search_video)
            .collect();
        let has_more = page < 50
            && data["numPages"]
                .as_u64()
                .is_some_and(|last| u64::from(page) < last);
        Ok(json!({ "videos": videos, "has_more": has_more }))
    }

    pub(crate) fn detail(&self, input: &str) -> Result<Value, CoreError> {
        let target = match link_target(input)? {
            LinkTarget::Video(bvid, page) => (bvid, page),
            LinkTarget::Short(url) => {
                let response = self
                    .client
                    .get(url)
                    .send()
                    .map_err(|_| CoreError::Network)?;
                check_status(response.status())?;
                match link_target(response.url().as_str())? {
                    LinkTarget::Video(bvid, page) => (bvid, page),
                    LinkTarget::Short(_) => {
                        return Err(CoreError::Invalid("短链接未指向 B 站视频"));
                    }
                }
            }
        };
        let (parameter, identifier) = match &target.0 {
            VideoId::Bvid(bvid) => ("bvid", bvid.clone()),
            VideoId::Aid(aid) => ("aid", aid.to_string()),
        };
        let envelope = self.read_json("/x/web-interface/view", &[(parameter, &identifier)])?;
        let data = get_data(&envelope)?;
        let bvid = data["bvid"]
            .as_str()
            .filter(|bvid| is_bvid(bvid))
            .ok_or(CoreError::Source("来源缺少有效的视频标识"))?;
        video_detail(data, bvid, target.1)
    }

    pub(crate) fn library_session(&self) -> Result<LibrarySession, CoreError> {
        self.auth.library_session()
    }

    pub(crate) fn check_library_session(&self, session: &LibrarySession) -> Result<(), CoreError> {
        self.auth.with_library_revision(session.revision, || Ok(()))
    }

    pub(crate) fn creator_page(
        &self,
        session: &LibrarySession,
        mid: u64,
        page: u32,
    ) -> Result<Value, CoreError> {
        let key = self.signing_key()?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| CoreError::Source("请检查系统日期和时间"))?
            .as_secs();
        let query = format!("mid={mid}&order=pubdate&pn={page}&ps=30&tid=0&wts={now}");
        let signature = Md5::digest(format!("{query}{key}"));
        self.library_json(
            session,
            &format!("/x/space/wbi/arc/search?{query}&w_rid={signature:x}"),
            &[],
        )
    }

    pub(crate) fn library_json(
        &self,
        session: &LibrarySession,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<Value, CoreError> {
        self.check_library_session(session)?;
        let request = self.api_client.get(format!("{API}{path}")).query(query);
        let envelope = self.send_api_for(request, Some((session.revision, &session.cookies)))?;
        if envelope["code"].as_i64() == Some(-101) {
            return Err(CoreError::Account("哔哩哔哩登录已过期，请重新扫码"));
        }
        self.check_library_session(session)?;
        Ok(get_data(&envelope)?.clone())
    }

    pub(crate) fn resolve_library_item_for(
        &self,
        session: &LibrarySession,
        item: &RemoteItem,
    ) -> Result<Track, CoreError> {
        if !item.is_playable() {
            return Err(CoreError::Invalid("此条目没有可播放的 B 站视频"));
        }
        let data = self.library_json(
            session,
            "/x/web-interface/view",
            &[("bvid", item.bvid.clone())],
        )?;
        if data["bvid"].as_str() != Some(&item.bvid) {
            return Err(CoreError::NotFound("此视频已变更或无法访问"));
        }
        remote_track(&data, item)
    }

    pub(crate) fn stream(&self, track: &Track, skip: usize) -> Result<Value, CoreError> {
        playable_stream(&self.dash(track)?, track, skip)
    }

    pub(crate) fn video_stream(&self, track: &Track) -> Result<Value, CoreError> {
        playable_video(&self.dash(track)?, track)
    }

    fn dash(&self, track: &Track) -> Result<Value, CoreError> {
        track.validate()?;
        if track.local_path.is_some() {
            return Err(CoreError::Invalid("本地音频应由设备直接打开"));
        }
        let envelope = self.read_json(
            "/x/player/playurl",
            &[
                ("bvid", track.bvid.as_str()),
                ("cid", &track.cid.to_string()),
                ("fnval", "16"),
                ("qn", "16"),
                ("fourk", "1"),
            ],
        )?;
        Ok(get_data(&envelope)?.clone())
    }

    fn signing_key(&self) -> Result<String, CoreError> {
        if let Ok(cache) = self.signing_key.lock()
            && let Some((saved_at, key)) = cache.as_ref()
            && saved_at.elapsed() < SIGNING_KEY_TTL
        {
            return Ok(key.clone());
        }

        // The anonymous nav response carries the signing images even when code is -101.
        let nav = self.read_json("/x/web-interface/nav", &[])?;
        let images = &nav["data"]["wbi_img"];
        let raw = format!(
            "{}{}",
            image_key(&images["img_url"]),
            image_key(&images["sub_url"])
        );
        if raw.len() != 64 || !raw.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(CoreError::Source("暂时无法取得搜索参数，请稍后重试"));
        }
        let key: String = WBI_ORDER
            .into_iter()
            .map(|index| char::from(raw.as_bytes()[index]))
            .collect();
        if let Ok(mut cache) = self.signing_key.lock() {
            *cache = Some((Instant::now(), key.clone()));
        }
        Ok(key)
    }

    fn read_json(&self, path: &str, query: &[(&str, &str)]) -> Result<Value, CoreError> {
        self.send_api(self.api_client.get(format!("{API}{path}")).query(query))
    }

    fn send_api(&self, request: RequestBuilder) -> Result<Value, CoreError> {
        let credential = self.auth.credential(false)?;
        self.send_api_for(
            request,
            credential
                .as_ref()
                .map(|(revision, cookies)| (*revision, cookies)),
        )
    }

    fn send_api_for(
        &self,
        request: RequestBuilder,
        credential: Option<(u64, &Cookies)>,
    ) -> Result<Value, CoreError> {
        // This client follows no redirects. Credentials stay on api.bilibili.com.
        let mut request = request
            .header(ACCEPT, "application/json")
            .header(REFERER, WEB);
        if let Some((_, cookies)) = credential {
            request = request.header(COOKIE, cookies.header());
        }
        let envelope = read_response(request.send().map_err(|_| CoreError::Network)?)?;
        if envelope["code"].as_i64() == Some(-101)
            && let Some((revision, _)) = credential
        {
            self.auth.expire(revision)?;
        }
        Ok(envelope)
    }
}

fn remote_track(data: &Value, item: &RemoteItem) -> Result<Track, CoreError> {
    let detail = video_detail(data, &item.bvid, item.page)?;
    let tracks = detail["tracks"]
        .as_array()
        .ok_or(CoreError::Source("来源缺少视频分段 信息"))?;
    let selected = if let Some(cid) = item.cid.filter(|&cid| cid > 0) {
        tracks
            .iter()
            .find(|track| track["cid"].as_i64() == Some(cid))
    } else if let Some(page) = item.page.filter(|&page| page > 0) {
        data["pages"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|part| part["page"].as_u64() == Some(u64::from(page)))
            .and_then(|part| tracks.iter().find(|track| track["cid"] == part["cid"]))
    } else {
        tracks.first()
    };
    let selected = selected.ok_or(CoreError::NotFound("原视频分段 已无法访问"))?;
    Ok(serde_json::from_value(selected.clone())?)
}

fn qr_matrix(raw: &str, key: &str) -> Result<Vec<String>, CoreError> {
    let valid = raw.len() <= 1024
        && Url::parse(raw).is_ok_and(|url| {
            let official_scan = matches!(
                (url.host_str(), url.path()),
                (Some("account.bilibili.com"), "/h5/account-h5/auth/scan-web")
                    | (Some("passport.bilibili.com"), "/h5-app/passport/login/scan")
            );
            url.scheme() == "https"
                && official_scan
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && url
                    .query_pairs()
                    .any(|(name, value)| name == "qrcode_key" && value == key)
        });
    if !valid {
        return Err(CoreError::Source("哔哩哔哩返回的扫码地址无效"));
    }
    let qr = QrCode::new(raw).map_err(|_| CoreError::Source("无法生成哔哩哔哩登录二维码"))?;
    Ok(qr
        .to_colors()
        .chunks(qr.width())
        .map(|row| {
            row.iter()
                .map(|color| if *color == Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect())
}

enum LinkTarget {
    Video(VideoId, Option<u32>),
    Short(Url),
}

#[derive(Debug, PartialEq, Eq)]
enum VideoId {
    Bvid(String),
    Aid(u64),
}

fn parse_video_id(raw: &str) -> Option<VideoId> {
    let prefix = raw.get(..2)?;
    let suffix = &raw[2..];
    if prefix.eq_ignore_ascii_case("bv") {
        let bvid = format!("BV{suffix}");
        return is_bvid(&bvid).then_some(VideoId::Bvid(bvid));
    }
    if prefix.eq_ignore_ascii_case("av") && suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return suffix
            .parse::<u64>()
            .ok()
            .filter(|&id| id > 0)
            .map(VideoId::Aid);
    }
    None
}

fn link_target(input: &str) -> Result<LinkTarget, CoreError> {
    for item in input.split_whitespace() {
        let item = item.trim_matches(['(', ')', '[', ']', '【', '】', '，', '。', '、', '；', ',']);
        if let Some(id) = parse_video_id(item) {
            return Ok(LinkTarget::Video(id, None));
        }
        let candidate = if item.starts_with("b23.tv/") || item.starts_with("www.bilibili.com/") {
            format!("https://{item}")
        } else {
            item.to_owned()
        };
        let Ok(mut url) = Url::parse(&candidate) else {
            continue;
        };
        if url.scheme() == "http" && url.port().is_none() {
            let _ = url.set_scheme("https");
        }
        if !is_bili_link(&url) {
            continue;
        }
        if url.host_str() == Some("b23.tv") {
            return Ok(LinkTarget::Short(url));
        }
        let page = url
            .query_pairs()
            .find(|(key, _)| key == "p")
            .and_then(|(_, value)| value.parse::<u32>().ok())
            .filter(|&value| value > 0);
        if let Some(mut parts) = url.path_segments()
            && parts.next() == Some("video")
            && let Some(id) = parts.next().and_then(parse_video_id)
        {
            return Ok(LinkTarget::Video(id, page));
        }
    }
    Err(CoreError::Invalid(
        "请输入 B 站视频链接、短链接或 视频编号（BV 号）",
    ))
}

fn is_bili_link(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|host| host == "b23.tv" || is_domain(host, "bilibili.com"))
}

fn is_domain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn trusted_asset_url(raw: &str, domains: &[&str]) -> Option<String> {
    let text = if raw.starts_with("//") {
        format!("https:{raw}")
    } else {
        raw.to_owned()
    };
    let mut url = Url::parse(&text).ok()?;
    if url.scheme() == "http" && url.port().is_none() {
        url.set_scheme("https").ok()?;
    }
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let host = url.host_str()?;
    domains
        .iter()
        .any(|domain| is_domain(host, domain))
        .then(|| url.into())
}

fn read_response(response: Response) -> Result<Value, CoreError> {
    check_status(response.status())?;
    let mut content = Vec::new();
    response
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut content)
        .map_err(|_| CoreError::Network)?;
    if content.len() as u64 > MAX_JSON_BYTES {
        return Err(CoreError::Source("来源返回的数据超出预期大小"));
    }
    serde_json::from_slice(&content).map_err(|_| CoreError::Source("来源返回的数据格式异常"))
}

fn check_status(status: StatusCode) -> Result<(), CoreError> {
    match status.as_u16() {
        200..=299 => Ok(()),
        412 | 429 => Err(CoreError::RateLimited),
        401 | 403 => Err(CoreError::Permission("当前内容需要访问权限")),
        404 => Err(CoreError::NotFound("视频已下架或链接无效")),
        _ => Err(CoreError::Source("来源暂时不可用，请稍后重试")),
    }
}

fn get_data(envelope: &Value) -> Result<&Value, CoreError> {
    match envelope["code"].as_i64() {
        Some(0) => envelope
            .get("data")
            .filter(|value| value.is_object())
            .ok_or(CoreError::Source("来源缺少有效数据")),
        Some(-352 | -412 | -509) => Err(CoreError::RateLimited),
        Some(-101 | -403 | 62004 | 62012) => Err(CoreError::Permission(
            "此视频有访问限制，请确认登录状态和所在地区",
        )),
        Some(-404 | 62002) => Err(CoreError::NotFound("视频已下架或链接无效")),
        _ => Err(CoreError::Source("来源暂时无法提供内容，请稍后重试")),
    }
}

fn image_key(image: &Value) -> &str {
    image
        .as_str()
        .and_then(|url| url.rsplit('/').next())
        .and_then(|file| file.split_once('.'))
        .map_or("", |(key, _)| key)
}

fn signed_query(keyword: &str, page: u32, timestamp: u64, key: &str) -> String {
    let keyword: String = keyword
        .chars()
        .filter(|ch| !"!'()*".contains(*ch))
        .collect();
    let query = form_urlencoded::Serializer::new(String::new())
        .append_pair("keyword", &keyword)
        .append_pair("page", &page.to_string())
        .append_pair("search_type", "video")
        .append_pair("wts", &timestamp.to_string())
        .finish();
    let signature = Md5::digest(format!("{query}{key}"));
    format!("{query}&w_rid={signature:x}")
}

pub(crate) fn cover(value: &Value) -> String {
    value
        .as_str()
        .and_then(|url| trusted_asset_url(url, &["hdslb.com"]))
        .unwrap_or_default()
}

fn search_video(item: &Value) -> Option<Video> {
    let bvid = item["bvid"].as_str().filter(|bvid| is_bvid(bvid))?;
    let title = clean_title(item["title"].as_str()?);
    let duration_ms = item["duration"]
        .as_str()
        .and_then(parse_clock)
        .or_else(|| {
            item["duration"]
                .as_i64()
                .map(|seconds| seconds.saturating_mul(1_000))
        })
        .unwrap_or(0)
        .max(0);
    Some(Video {
        bvid: bvid.to_owned(),
        title,
        artist: item["author"].as_str().unwrap_or_default().to_owned(),
        cover_url: cover(&item["pic"]),
        duration_ms,
    })
}

fn clean_title(title: &str) -> String {
    title
        .replace("<em class=\"keyword\">", "")
        .replace("</em>", "")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn parse_clock(duration: &str) -> Option<i64> {
    let parts: Vec<_> = duration.split(':').collect();
    if !(1..=3).contains(&parts.len()) {
        return None;
    }
    let seconds = parts.iter().try_fold(0_i64, |total, part| {
        let value = part.parse::<i64>().ok()?.max(0);
        total.checked_mul(60)?.checked_add(value)
    })?;
    seconds.checked_mul(1000)
}

fn video_detail(data: &Value, bvid: &str, requested_page: Option<u32>) -> Result<Value, CoreError> {
    let title = data["title"]
        .as_str()
        .filter(|title| !title.trim().is_empty())
        .ok_or(CoreError::Source("视频缺少标题"))?;
    let artist = data["owner"]["name"].as_str().unwrap_or_default();
    let cover_url = cover(&data["pic"]);
    let mut selected_index = 0;
    let pages = data["pages"].as_array();
    let mut tracks = Vec::new();
    let multi = pages.is_some_and(|pages| pages.len() > 1);
    for page in pages.into_iter().flatten() {
        let Some(cid) = page["cid"].as_i64().filter(|&cid| cid > 0) else {
            continue;
        };
        let part = page["part"]
            .as_str()
            .filter(|title| !title.trim().is_empty());
        let track_title = if multi { part.unwrap_or(title) } else { title };
        if let Some(requested_page) = requested_page
            && page["page"].as_u64() == Some(u64::from(requested_page))
        {
            selected_index = tracks.len();
        }
        tracks.push(Track {
            bvid: bvid.to_owned(),
            cid,
            title: track_title.to_owned(),
            artist: artist.to_owned(),
            cover_url: cover_url.clone(),
            duration_ms: page["duration"]
                .as_i64()
                .unwrap_or(0)
                .max(0)
                .saturating_mul(1000),
            local_path: None,
        });
    }
    if tracks.is_empty() {
        return Err(CoreError::NotFound("该视频没有可播放的分段"));
    }
    Ok(json!({ "tracks": tracks, "selected_index": selected_index }))
}

fn playable_stream(data: &Value, track: &Track, skip: usize) -> Result<Value, CoreError> {
    let audio = &data["dash"]["audio"];
    if data["dash"].get("audio").is_some() && audio.is_null() {
        return Err(CoreError::NoAudio);
    }
    let audio = audio
        .as_array()
        .ok_or(CoreError::Source("该内容当前没有可用的音频流"))?;
    if audio.is_empty() {
        return Err(CoreError::NoAudio);
    }
    let mut streams: Vec<_> = audio
        .iter()
        .flat_map(|item| {
            let mime = item["mimeType"]
                .as_str()
                .or_else(|| item["mime_type"].as_str())
                .unwrap_or("audio/mp4");
            let primary = item["baseUrl"].as_str().or_else(|| item["base_url"].as_str());
            let backups = item["backupUrl"].as_array().or_else(|| item["backup_url"].as_array());
            primary.into_iter()
                .chain(backups.into_iter().flatten().filter_map(Value::as_str))
                .filter(|_| mime.starts_with("audio/"))
                .filter_map(|url| trusted_asset_url(url, &["bilivideo.com", "bilivideo.cn", "bilibili.com", "akamaized.net"]))
                .map(|url| (item["bandwidth"].as_u64().unwrap_or(0), url, mime))
                .collect::<Vec<_>>()
        })
        .collect();
    streams.sort_by_key(|(bandwidth, _, _)| std::cmp::Reverse(*bandwidth));
    if streams.is_empty() {
        return Err(CoreError::Source("该内容当前没有可用的音频流"));
    }
    let (bandwidth, url, mime) = streams.get(skip).ok_or(CoreError::NoAudioCandidate)?;
    let quality = if *bandwidth > 0 {
        format!("{} kbps", bandwidth / 1_000)
    } else {
        "AAC".into()
    };
    Ok(json!({
        "url": url, "mime": mime, "quality": quality,
        "headers": stream_headers(track),
    }))
}

fn playable_video(data: &Value, track: &Track) -> Result<Value, CoreError> {
    let url = data["dash"]["video"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| {
            item["codecid"].as_u64() == Some(7)
                || item["codecs"]
                    .as_str()
                    .is_some_and(|codec| codec.starts_with("avc1."))
        })
        .filter_map(|item| {
            let height = item["height"].as_u64()?;
            let width = item["width"].as_u64()?;
            if !(1..=1920).contains(&width) || !(1..=1080).contains(&height) {
                return None;
            }
            // Prefer a moderate 480p picture, including portrait videos.
            let edge = width.min(height);
            Some(((edge > 480, edge.abs_diff(480)), stream_url(item)?))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, url)| url)
        .ok_or(CoreError::Source("该曲目暂时没有可播放的视频"))?;
    Ok(json!({"url": url, "mime": "video/mp4", "headers": stream_headers(track)}))
}

fn stream_headers(track: &Track) -> Value {
    json!({
        REFERER.as_str(): format!("{WEB}video/{}/", track.bvid),
        USER_AGENT.as_str(): CLIENT_NAME,
    })
}

fn stream_url(item: &Value) -> Option<String> {
    let primary = item["baseUrl"]
        .as_str()
        .or_else(|| item["base_url"].as_str());
    let backups = item["backupUrl"]
        .as_array()
        .or_else(|| item["backup_url"].as_array());
    primary
        .into_iter()
        .chain(backups.into_iter().flatten().filter_map(Value::as_str))
        .find_map(|url| {
            trusted_asset_url(
                url,
                &[
                    "bilivideo.com",
                    "bilivideo.cn",
                    "bilibili.com",
                    "akamaized.net",
                ],
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_resolves_the_original_part_even_after_reordering() {
        let data = json!({"title":"合集","pages":[
            {"cid":30,"page":1,"part":"新分段","duration":21},
            {"cid":20,"page":2,"part":"原分段","duration":45}
        ]});
        let mut item = RemoteItem {
            bvid: "BV1GJ411x7h7".into(),
            cid: Some(20),
            page: Some(1),
            ..Default::default()
        };
        assert_eq!(remote_track(&data, &item).unwrap().cid, 20);
        item.cid = Some(10);
        assert!(matches!(
            remote_track(&data, &item),
            Err(CoreError::NotFound(_))
        ));
        item.cid = None;
        assert_eq!(remote_track(&data, &item).unwrap().cid, 30);
        item.page = Some(3);
        assert!(matches!(
            remote_track(&data, &item),
            Err(CoreError::NotFound(_))
        ));
    }

    #[test]
    fn share_text_resolves_the_selected_part_and_limits_hosts() {
        let LinkTarget::Video(id, page) =
            link_target("【歌曲】 https://www.bilibili.com/video/BV1GJ411x7h7/?p=2").unwrap()
        else {
            panic!("expected a video link");
        };
        assert_eq!(id, VideoId::Bvid("BV1GJ411x7h7".into()));
        assert_eq!(page, Some(2));
        assert!(matches!(
            link_target("https://www.bilibili.com/video/av170001/?p=3").unwrap(),
            LinkTarget::Video(VideoId::Aid(170001), Some(3))
        ));
        assert!(link_target("https://notbilibili.com/video/BV1GJ411x7h7").is_err());
        assert!(
            link_target("https://www.bilibili.com@another.example/video/BV1GJ411x7h7").is_err()
        );
        assert!(link_target("https://b23.tv:1234/123").is_err());
    }

    #[test]
    fn selected_index_follows_source_page_even_if_metadata_is_sparse() {
        let detail = video_detail(
            &json!({
                "title":"专辑", "owner":{"name":"音乐人"},
                "pages":[{"page":1,"cid":101,"part":"一","duration":96},
                         {"page":3,"cid":103,"part":"三","duration":120}]
            }),
            "BV1GJ411x7h7",
            Some(3),
        )
        .unwrap();
        assert_eq!(detail["selected_index"], 1);
        assert_eq!(detail["tracks"][1]["cid"], 103);
        assert_eq!(detail["tracks"][1]["duration_ms"], 120_000);
    }

    #[test]
    fn streams_are_sorted_and_require_a_trusted_media_host() {
        let track = Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 1,
            title: "示例".into(),
            artist: String::new(),
            cover_url: String::new(),
            duration_ms: 10_000,
            local_path: None,
        };
        let data = json!({"dash":{"audio":[
            {"base_url":"//cdn.bilivideo.com/low.m4s","bandwidth":60_000},
            {"baseUrl":"https://localhost/nope","bandwidth":300_000},
            {"baseUrl":"https://cdn.bilivideo.com/high.m4s","bandwidth":120_000}
        ]}});
        assert_eq!(
            playable_stream(&data, &track, 0).unwrap()["quality"],
            "120 kbps"
        );
        assert_eq!(
            playable_stream(&data, &track, 1).unwrap()["url"],
            "https://cdn.bilivideo.com/low.m4s"
        );
        assert!(matches!(
            playable_stream(&data, &track, 2),
            Err(CoreError::NoAudioCandidate)
        ));
        assert!(matches!(
            playable_stream(&json!({"dash":{"audio":[]}}), &track, 0),
            Err(CoreError::NoAudio)
        ));
        assert!(matches!(
            playable_stream(&json!({}), &track, 0),
            Err(CoreError::Source(_))
        ));
    }

    #[test]
    fn audio_backup_urls_are_available_as_fallback_candidates() {
        let track = Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 1,
            title: "示例".into(),
            artist: String::new(),
            cover_url: String::new(),
            duration_ms: 10_000,
            local_path: None,
        };
        let data = json!({"dash":{"audio":[{
            "baseUrl":"https://cdn.bilivideo.com/main.m4s",
            "backupUrl":["https://untrusted.example/file", "https://backup.bilivideo.com/audio.m4s"],
            "bandwidth":120_000
        }]}});
        assert_eq!(playable_stream(&data, &track, 0).unwrap()["url"], "https://cdn.bilivideo.com/main.m4s");
        assert_eq!(playable_stream(&data, &track, 1).unwrap()["url"], "https://backup.bilivideo.com/audio.m4s");
        assert!(playable_stream(&data, &track, 2).is_err());
    }

    #[test]
    fn picture_uses_the_matching_part_and_a_supported_codec_at_modest_resolution() {
        let track = Track {
            bvid: "BV1GJ411x7h7".into(),
            cid: 20,
            title: "示例".into(),
            artist: String::new(),
            cover_url: String::new(),
            duration_ms: 10_000,
            local_path: None,
        };
        let data = json!({"dash": {"video": [
            {"codecid": 12, "width": 852, "height": 480, "baseUrl": "https://cdn.bilivideo.com/hevc.m4s"},
            {"codecid": 7, "width": 1280, "height": 720, "baseUrl": "https://cdn.bilivideo.com/large.m4s"},
            {"codecs": "avc1.64001f", "width": 480, "height": 852,
             "base_url": "https://example.org/not-allowed", "backup_url": ["https://cdn.bilivideo.com/portrait.m4s"]},
            {"codecid": 7, "width": 640, "height": 360, "baseUrl": "https://cdn.bilivideo.com/small.m4s"}
        ]}});
        let stream = playable_video(&data, &track).unwrap();
        assert_eq!(stream["url"], "https://cdn.bilivideo.com/portrait.m4s");
        assert_eq!(
            stream["headers"]["referer"],
            "https://www.bilibili.com/video/BV1GJ411x7h7/"
        );
        assert!(playable_video(&json!({"dash":{"audio":[{}]}}), &track).is_err());
    }
}
