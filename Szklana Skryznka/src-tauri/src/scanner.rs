use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use sqlx::{SqlitePool, Row};
use serde_json::Value;
use tracing::{info, warn};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineMetadata {
    pub synopsis: String,
    pub rating: f64,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub directors: Vec<String>,
    pub cast: Vec<String>,
    pub genres: Vec<String>,
    pub runtime: Option<i32>,
    pub rt_score: Option<String>,
    pub imdb_score: Option<String>,
    pub imdb_id: Option<String>,
}

/// Helper to parse frame rates like "24/1" or "23976/1000" into f64
fn parse_frame_rate(fr_str: &str) -> Option<f64> {
    if let Some(pos) = fr_str.find('/') {
        let num = fr_str[..pos].parse::<f64>().ok()?;
        let den = fr_str[pos + 1..].parse::<f64>().ok()?;
        if den > 0.0 {
            return Some(num / den);
        }
    } else {
        return fr_str.parse::<f64>().ok();
    }
    None
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn get_http_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(12))
            .pool_max_idle_per_host(8)
            .user_agent("SzklanaSkryznka/1.0")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

fn strip_html(html: &str) -> String {
    let mut result = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            result.push(c);
        }
    }
    result.replace("&nbsp;", " ")
          .replace("&amp;", "&")
          .replace("&quot;", "\"")
          .replace("&apos;", "'")
          .trim()
          .to_string()
}

async fn fetch_tvmaze_metadata(title: &str, _year: Option<i32>) -> Option<OnlineMetadata> {
    let client = get_http_client();
    let query_url = format!(
        "https://api.tvmaze.com/singlesearch/shows?q={}&embed=cast",
        urlencode(title)
    );

    if let Ok(res) = client.get(&query_url).send().await {
        if res.status().is_success() {
            if let Ok(parsed) = res.json::<Value>().await {
                let summary_html = parsed["summary"].as_str().unwrap_or("").to_string();
                let synopsis = if summary_html.is_empty() {
                    "No description available.".to_string()
                } else {
                    strip_html(&summary_html)
                };

                let rating = parsed["rating"]["average"].as_f64().unwrap_or(7.5);
                let poster_path = parsed["image"]["original"].as_str()
                    .or_else(|| parsed["image"]["medium"].as_str())
                    .map(|s| s.to_string());

                let mut genres = Vec::new();
                if let Some(genres_arr) = parsed["genres"].as_array() {
                    for g in genres_arr {
                        if let Some(g_str) = g.as_str() {
                            genres.push(g_str.to_string());
                        }
                    }
                }

                let mut cast = Vec::new();
                if let Some(cast_arr) = parsed["_embedded"]["cast"].as_array() {
                    for member in cast_arr.iter().take(5) {
                        if let Some(actor_name) = member["person"]["name"].as_str() {
                            cast.push(actor_name.to_string());
                        }
                    }
                }

                let directors = vec!["TVmaze Producer".to_string()];

                let mut runtime = None;
                if let Some(r_mins) = parsed["runtime"].as_i64() {
                    if r_mins > 0 {
                        runtime = Some((r_mins * 60) as i32);
                    }
                }

                let rt_score = Some(format!("{}%", (rating * 10.0) as i32));
                let imdb_score = Some(format!("{:.1}", rating));

                return Some(OnlineMetadata {
                    synopsis,
                    rating,
                    poster_path,
                    backdrop_path: None,
                    directors,
                    cast,
                    genres,
                    runtime,
                    rt_score,
                    imdb_score,
                    imdb_id: None,
                });
            }
        }
    }
    None
}

async fn fetch_jikan_metadata(title: &str, _year: Option<i32>) -> Option<OnlineMetadata> {
    let client = get_http_client();
        
    let query_url = format!(
        "https://api.jikan.moe/v4/anime?q={}&limit=1",
        urlencode(title)
    );

    if let Ok(res) = client.get(&query_url).send().await {
        if res.status().is_success() {
            if let Ok(parsed) = res.json::<Value>().await {
                if let Some(data_arr) = parsed["data"].as_array() {
                    if !data_arr.is_empty() {
                        let anime = &data_arr[0];
                        let synopsis = anime["synopsis"].as_str()
                            .unwrap_or("No description available.")
                            .to_string();

                        let rating = anime["score"].as_f64().unwrap_or(8.0);
                        
                        let poster_path = anime["images"]["jpg"]["large_image_url"]
                            .as_str()
                            .or_else(|| anime["images"]["jpg"]["image_url"].as_str())
                            .map(|s| s.to_string());

                        let mut genres = Vec::new();
                        if let Some(genres_arr) = anime["genres"].as_array() {
                            for g in genres_arr {
                                if let Some(g_name) = g["name"].as_str() {
                                    genres.push(g_name.to_string());
                                }
                            }
                        }

                        let mut directors = Vec::new();
                        if let Some(studios_arr) = anime["studios"].as_array() {
                            for s in studios_arr {
                                if let Some(s_name) = s["name"].as_str() {
                                    directors.push(s_name.to_string());
                                }
                            }
                        }
                        if directors.is_empty() {
                            directors.push("Anime Studio".to_string());
                        }

                        let cast = vec!["Voice Actor".to_string()];

                        let rt_score = Some(format!("{}%", (rating * 10.0) as i32));
                        let imdb_score = Some(format!("{:.1}", rating));

                        return Some(OnlineMetadata {
                            synopsis,
                            rating,
                            poster_path,
                            backdrop_path: None,
                            directors,
                            cast,
                            genres,
                            runtime: None,
                            rt_score,
                            imdb_score,
                            imdb_id: None,
                        });
                    }
                }
            }
        }
    }
    None
}

/// Download standard TMDb poster locally to the app data directory
pub async fn download_poster_locally(app: &tauri::AppHandle, remote_path: &str) -> Option<String> {
    use tauri::Manager;
    if remote_path.is_empty() {
        return None;
    }
    // Check if it's already a local file path
    if std::path::Path::new(remote_path).exists() {
        return Some(remote_path.to_string());
    }

    // Determine TMDb URL
    let url = if remote_path.starts_with("http://") || remote_path.starts_with("https://") {
        remote_path.to_string()
    } else if remote_path.starts_with('/') {
        format!("https://image.tmdb.org/t/p/w500{}", remote_path)
    } else {
        format!("https://image.tmdb.org/t/p/w500/{}", remote_path)
    };

    // Allowlist trusted HTTPS poster hosts to prevent SSRF
    let allowed_hosts = [
        "https://image.tmdb.org/",
        "https://static.tvmaze.com/",
        "https://cdn.myanimelist.net/",
        "https://s4.anilist.co/",
        "https://artworks.thetvdb.com/",
    ];
    if !allowed_hosts.iter().any(|prefix| url.starts_with(prefix)) {
        return None;
    }

    // Prepare destination path in app_data_dir/posters/
    let app_dir = app.path().app_data_dir().ok()?;
    let posters_dir = app_dir.join("posters");
    if !tokio::fs::try_exists(&posters_dir).await.unwrap_or(false) {
        let _ = tokio::fs::create_dir_all(&posters_dir).await;
    }

    let extension = if url.contains(".png") { "png" } else if url.contains(".webp") { "webp" } else { "jpg" };
    let unique_name = format!("{}.{}", uuid::Uuid::new_v4(), extension);
    let destination_path = posters_dir.join(&unique_name);

    info!("Downloading remote poster: {} -> {:?}", url, destination_path);

    // Fetch with status, MIME, and 10 MB size guard
    let client = get_http_client();
    if let Ok(res) = client.get(&url).send().await {
        if !res.status().is_success() {
            return None;
        }
        let is_image = res
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.to_ascii_lowercase().starts_with("image/"))
            .unwrap_or(false);
        if !is_image {
            return None;
        }
        if let Some(len) = res.content_length() {
            if len > 10 * 1024 * 1024 {
                return None;
            }
        }
        if let Ok(bytes) = res.bytes().await {
            if !bytes.is_empty() && bytes.len() <= 10 * 1024 * 1024 && tokio::fs::write(&destination_path, bytes).await.is_ok() {
                return Some(destination_path.to_string_lossy().to_string());
            }
        }
    }
    None
}

/// Fetch IMDb and Rotten Tomatoes ratings dynamically from OMDb API (supports exact `imdb_id` cross-link)
pub async fn fetch_omdb_ratings(
    title: &str,
    year: Option<i32>,
    api_key: &str,
) -> Option<(Option<String>, Option<String>, Option<String>)> {
    fetch_omdb_ratings_with_id(title, year, None, api_key).await
}

pub async fn fetch_omdb_ratings_with_id(
    title: &str,
    year: Option<i32>,
    imdb_id_hint: Option<&str>,
    api_key: &str,
) -> Option<(Option<String>, Option<String>, Option<String>)> {
    let client = get_http_client();
    let mut req = if let Some(id) = imdb_id_hint.filter(|s| s.starts_with("tt")) {
        client.get("https://www.omdbapi.com/").query(&[("apikey", api_key), ("i", id)])
    } else {
        client.get("https://www.omdbapi.com/").query(&[("apikey", api_key), ("t", title)])
    };
        
    let year_str = year.map(|y| y.to_string());
    if imdb_id_hint.is_none() {
        if let Some(ref y) = year_str {
            req = req.query(&[("y", y)]);
        }
    }

    if let Ok(res) = req.send().await {
        if let Ok(value) = res.json::<serde_json::Value>().await {
            if value.get("Response").and_then(|r| r.as_str()) == Some("True") {
                let imdb_score = value.get("imdbRating").and_then(|r| r.as_str()).filter(|s| *s != "N/A").map(|s| s.to_string());
                let imdb_id = value.get("imdbID").and_then(|r| r.as_str()).filter(|s| *s != "N/A").map(|s| s.to_string());
                
                let mut rt_score = None;
                if let Some(ratings) = value.get("Ratings").and_then(|r| r.as_array()) {
                    for rating in ratings {
                        if rating.get("Source").and_then(|s| s.as_str()) == Some("Rotten Tomatoes") {
                            rt_score = rating.get("Value").and_then(|v| v.as_str()).filter(|s| *s != "N/A").map(|s| s.to_string());
                        }
                    }
                }
                return Some((imdb_score, rt_score, imdb_id));
            }
        }
    }
    None
}

/// Multi-signal TMDb candidate scorer: ranks candidates by normalized title/original_title overlap,
/// release year proximity, poster presence, and vote count instead of blindly picking `results[0]`.
pub(crate) fn score_tmdb_candidate(candidate: &Value, query: &str, target_year: Option<i32>) -> f64 {
    let norm = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let q_norm = norm(query);
    let q_tokens: std::collections::HashSet<&str> = q_norm.split_whitespace().collect();

    let mut best_title_score = 0.0_f64;
    for key in ["title", "name", "original_title", "original_name"] {
        if let Some(raw) = candidate[key].as_str() {
            let c_norm = norm(raw);
            if c_norm.is_empty() {
                continue;
            }
            if c_norm == q_norm {
                best_title_score = best_title_score.max(60.0);
            } else {
                let c_tokens: std::collections::HashSet<&str> = c_norm.split_whitespace().collect();
                let inter = q_tokens.intersection(&c_tokens).count() as f64;
                let union = q_tokens.union(&c_tokens).count().max(1) as f64;
                let jaccard = inter / union;
                best_title_score = best_title_score.max(jaccard * 50.0);
            }
        }
    }

    let mut year_score = 0.0_f64;
    if let Some(ty) = target_year {
        let cand_year = candidate["release_date"]
            .as_str()
            .or_else(|| candidate["first_air_date"].as_str())
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok());
        if let Some(cy) = cand_year {
            let diff = (cy - ty).abs();
            year_score = match diff {
                0 => 40.0,
                1 => 20.0,
                2 => 5.0,
                _ => -15.0,
            };
        }
    }

    let poster_bonus = if candidate["poster_path"].as_str().is_some() { 5.0 } else { 0.0 };
    let votes = candidate["vote_count"].as_f64().unwrap_or(0.0);
    let pop_bonus = (votes + 1.0).ln().min(8.0);

    best_title_score + year_score + poster_bonus + pop_bonus
}

/// Native AniList GraphQL lookup for Anime & Animation (works without an API key; optional Bearer token).
pub async fn fetch_anilist_metadata(title: &str, api_key: Option<&str>) -> Option<OnlineMetadata> {
    let q = title.trim();
    if q.is_empty() {
        return None;
    }
    let query = r#"
        query ($search: String) {
            Media(search: $search, type: ANIME) {
                title { romaji english }
                description(asHtml: false)
                averageScore
                duration
                genres
                coverImage { large }
                bannerImage
            }
        }
    "#;
    let client = get_http_client();
    let mut req = client
        .post("https://graphql.anilist.co")
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .json(&serde_json::json!({ "query": query, "variables": { "search": q } }));
    if let Some(k) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        req = req.header("Authorization", format!("Bearer {}", k));
    }
    let res = req.send().await.ok()?;
    if !res.status().is_success() {
        return None;
    }
    let body: Value = res.json().await.ok()?;
    let m = body.get("data")?.get("Media")?;
    if m.is_null() {
        return None;
    }
    let raw_desc = m["description"].as_str().unwrap_or("No description available.");
    // Strip basic HTML tags AniList occasionally leaves in descriptions
    static RE_HTML: OnceLock<regex::Regex> = OnceLock::new();
    let re_html = RE_HTML.get_or_init(|| regex::Regex::new(r"<[^>]+>").unwrap());
    let synopsis = re_html.replace_all(raw_desc, "").trim().to_string();
    let rating = m["averageScore"].as_f64().map(|s| s / 10.0).unwrap_or(7.5);
    let runtime = m["duration"].as_i64().filter(|&d| d > 0).map(|d| (d * 60) as i32);
    let poster_path = m["coverImage"]["large"].as_str().map(|s| s.to_string());
    let backdrop_path = m["bannerImage"].as_str().map(|s| s.to_string());
    let genres = m["genres"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();

    Some(OnlineMetadata {
        synopsis: if synopsis.is_empty() { "No description available.".to_string() } else { synopsis },
        rating,
        poster_path,
        backdrop_path,
        directors: Vec::new(),
        cast: Vec::new(),
        genres,
        runtime,
        rt_score: None,
        imdb_score: Some(format!("{:.1}", rating)),
        imdb_id: None,
    })
}

/// User-configured Custom REST/JSON metadata database (configured in Settings → API Keys).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRestProvider {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    #[serde(default)]
    pub media_types: Vec<String>,
    pub url_template: String,
    #[serde(default)]
    pub auth_header_name: String,
    #[serde(default)]
    pub auth_header_value: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub results_path: String,
    #[serde(default)]
    pub title_path: String,
    #[serde(default)]
    pub synopsis_path: String,
    #[serde(default)]
    pub poster_path: String,
    #[serde(default)]
    pub poster_prefix: String,
    #[serde(default)]
    pub rating_path: String,
}

/// SSRF guard for user-defined REST providers: requires HTTPS and rejects loopback/private hosts.
pub(crate) fn validate_custom_rest_url(raw_url: &str) -> Result<(), String> {
    let trimmed = raw_url.trim();
    if !trimmed.starts_with("https://") {
        return Err("Custom database URL must start with https://".to_string());
    }
    let after_scheme = &trimmed["https://".len()..];
    let host_port = after_scheme.split('/').next().unwrap_or("");
    let host = host_port
        .trim_start_matches('[')
        .split(']')
        .next()
        .unwrap_or(host_port)
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    if host.is_empty()
        || host == "localhost"
        || host.ends_with(".local")
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || host.starts_with("0.")
    {
        return Err("Custom database URL cannot target localhost or private network addresses".to_string());
    }
    if let Some(rest) = host.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next().and_then(|n| n.parse::<u8>().ok()) {
            if (16..=31).contains(&second) {
                return Err("Custom database URL cannot target private 172.16.0.0/12 addresses".to_string());
            }
        }
    }
    Ok(())
}

/// Simple dot-path JSON extractor supporting nested object keys and numeric array indices (e.g. `data.items.0.title`).
pub(crate) fn extract_json_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Some(root);
    }
    let mut cur = root;
    for part in trimmed.split('.') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(arr) = cur.as_array() {
            let idx = p.parse::<usize>().ok()?;
            cur = arr.get(idx)?;
        } else {
            cur = cur.get(p)?;
        }
    }
    Some(cur)
}

/// Queries a user-defined Custom REST/JSON metadata database and maps the first matching result.
pub async fn fetch_custom_rest_metadata(
    provider: &CustomRestProvider,
    query: &str,
    year: Option<i32>,
) -> Result<(String, OnlineMetadata), String> {
    let year_str = year.map(|y| y.to_string()).unwrap_or_default();
    let url = provider
        .url_template
        .replace("{query}", &urlencode(query.trim()))
        .replace("{year}", &year_str)
        .replace("{api_key}", &urlencode(provider.api_key.trim()));
    validate_custom_rest_url(&url)?;

    let client = get_http_client();
    let mut req = client.get(&url).header("Accept", "application/json");
    if !provider.auth_header_name.trim().is_empty() && !provider.auth_header_value.trim().is_empty() {
        let hdr_val = provider
            .auth_header_value
            .replace("{api_key}", provider.api_key.trim());
        req = req.header(provider.auth_header_name.trim(), hdr_val);
    }

    let res = req.send().await.map_err(|e| format!("Network error: {}", e.without_url()))?;
    if !res.status().is_success() {
        return Err(format!("HTTP {} from {}", res.status().as_u16(), provider.name));
    }
    let body: Value = res.json().await.map_err(|e| format!("Invalid JSON response: {}", e))?;

    let container = extract_json_path(&body, &provider.results_path)
        .ok_or_else(|| format!("Results path '{}' not found in JSON", provider.results_path))?;
    let first = if let Some(arr) = container.as_array() {
        arr.first().ok_or_else(|| "No results returned".to_string())?
    } else {
        container
    };

    let matched_title = extract_json_path(first, &provider.title_path)
        .and_then(|v| v.as_str())
        .unwrap_or(query)
        .to_string();

    let synopsis = extract_json_path(first, &provider.synopsis_path)
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| "No description available.".to_string());

    let poster_path = extract_json_path(first, &provider.poster_path)
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            if s.starts_with("http://") || s.starts_with("https://") || provider.poster_prefix.is_empty() {
                s.to_string()
            } else {
                format!("{}{}", provider.poster_prefix.trim_end_matches('/'), s)
            }
        });

    let rating = extract_json_path(first, &provider.rating_path)
        .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok())))
        .unwrap_or(7.0);

    Ok((
        matched_title,
        OnlineMetadata {
            synopsis,
            rating,
            poster_path,
            backdrop_path: None,
            directors: Vec::new(),
            cast: Vec::new(),
            genres: Vec::new(),
            runtime: None,
            rt_score: None,
            imdb_score: Some(format!("{:.1}", rating)),
            imdb_id: None,
        },
    ))
}

/// Fetch metadata from TheTVDB v4 API (great for documentaries, TV series, and archival films).
/// Caches the bearer token in-memory per API key for fast repeat queries.
pub async fn fetch_thetvdb_metadata(
    title: &str,
    year: Option<i32>,
    media_type: &str,
    api_key: &str,
) -> Option<OnlineMetadata> {
    let key = api_key.trim();
    if key.is_empty() {
        return None;
    }

    static TVDB_TOKEN: OnceLock<std::sync::Mutex<Option<(String, String)>>> = OnceLock::new();
    let token_cache = TVDB_TOKEN.get_or_init(|| std::sync::Mutex::new(None));
    let client = get_http_client();

    let mut bearer = token_cache
        .lock()
        .ok()
        .and_then(|g| g.as_ref().and_then(|(k, tok)| if k == key { Some(tok.clone()) } else { None }));

    if bearer.is_none() {
        let login_res = client
            .post("https://api4.thetvdb.com/v4/login")
            .json(&serde_json::json!({ "apikey": key }))
            .send()
            .await
            .ok()?;
        if !login_res.status().is_success() {
            return None;
        }
        let login_json: Value = login_res.json().await.ok()?;
        let tok = login_json["data"]["token"].as_str()?.to_string();
        if let Ok(mut g) = token_cache.lock() {
            *g = Some((key.to_string(), tok.clone()));
        }
        bearer = Some(tok);
    }

    let tok = bearer?;
    let tvdb_type = if media_type == "TVShow" || media_type == "Episode" || media_type == "Anime" {
        "series"
    } else {
        "movie"
    };
    let (cleaned_title, extracted_year) = clean_filename(title);
    let q = if cleaned_title.trim().is_empty() { title.trim() } else { cleaned_title.trim() };
    let eff_year = year.or(extracted_year);

    let mut url = format!(
        "https://api4.thetvdb.com/v4/search?query={}&type={}",
        urlencode(q),
        tvdb_type
    );
    if let Some(y) = eff_year {
        url.push_str(&format!("&year={}", y));
    }

    let res = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", tok))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let parsed: Value = res.json().await.ok()?;
    let arr = parsed["data"].as_array()?;
    let first = arr.first()?;

    let synopsis = first["overview"]
        .as_str()
        .unwrap_or("No description available.")
        .to_string();
    let poster_path = first["image_url"]
        .as_str()
        .or_else(|| first["thumbnail"].as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let genres = first["genres"]
        .as_array()
        .map(|g| g.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();

    Some(OnlineMetadata {
        synopsis,
        rating: 7.0,
        poster_path,
        backdrop_path: None,
        directors: Vec::new(),
        cast: Vec::new(),
        genres,
        runtime: None,
        rt_score: None,
        imdb_score: None,
        imdb_id: None,
    })
}

/// Fetch metadata from TMDB if API key is present, otherwise fallback to TVmaze, Jikan, or high quality mock data
pub async fn fetch_online_metadata(
    title: &str,
    year: Option<i32>,
    media_type: &str,
    api_key: Option<String>,
    omdb_key: Option<String>,
) -> OnlineMetadata {
    let mut metadata = fetch_raw_online_metadata(title, year, media_type, api_key).await;

    // Get ratings from OMDB if key is configured (prefer exact imdb_id cross-link from TMDb to avoid wrong-remake matches)
    if let Some(ref o_key) = omdb_key {
        if !o_key.trim().is_empty() {
            if let Some((imdb_score, rt_score, imdb_id)) =
                fetch_omdb_ratings_with_id(title, year, metadata.imdb_id.as_deref(), o_key).await
            {
                if let Some(score) = imdb_score {
                    metadata.imdb_score = Some(score);
                }
                if let Some(score) = rt_score {
                    metadata.rt_score = Some(score);
                }
                if let Some(id) = imdb_id {
                    metadata.imdb_id = Some(id);
                }
            }
        }
    }

    metadata
}

async fn fetch_raw_online_metadata(
    title: &str,
    year: Option<i32>,
    media_type: &str,
    api_key: Option<String>,
) -> OnlineMetadata {
    // If it is a TV show, episode, or anime, clean the query title to extract series name
    let mut search_title = title.to_string();
    if media_type == "TVShow" || media_type == "Episode" || media_type == "Anime" {
        static RE_EPISODE: OnceLock<regex::Regex> = OnceLock::new();
        let re_episode = RE_EPISODE.get_or_init(|| {
            regex::Regex::new(r"(?i)\b(s\d{1,2}e\d{1,2}|season\s+\d+|episode\s+\d+|\d+x\d+)\b").unwrap()
        });
        if let Some(mat) = re_episode.find(title) {
            let idx = mat.start();
            search_title = title[..idx].trim().trim_end_matches('-').trim().to_string();
        }
    }
    if search_title.is_empty() {
        search_title = title.to_string();
    }

    // 1. Try TMDb first if API key is provided
    if let Some(key) = api_key {
        let key_trimmed = key.trim();
        if !key_trimmed.is_empty() {
            let client = get_http_client();
            let is_v4 = key_trimmed.len() > 45;

            // 1a. Support direct TMDb URLs (e.g. https://www.themoviedb.org/movie/901-city-lights?language=fr) or `tmdb:901`
            static RE_TMDB_URL: OnceLock<regex::Regex> = OnceLock::new();
            let re_tmdb_url = RE_TMDB_URL.get_or_init(|| {
                regex::Regex::new(r"(?i)(?:themoviedb\.org/(movie|tv)/(\d+)|^tmdb:(?:(movie|tv):)?(\d+)$)").unwrap()
            });

            let query_type = if media_type == "TVShow" || media_type == "Episode" || media_type == "Anime" { "tv" } else { "movie" };
            let mut resolved_id: Option<(String, i64, Option<Value>)> = None;

            if let Some(caps) = re_tmdb_url.captures(search_title.trim()) {
                let kind = caps.get(1)
                    .or_else(|| caps.get(3))
                    .map(|m| m.as_str().to_lowercase())
                    .unwrap_or_else(|| query_type.to_string());
                if let Some(id_val) = caps.get(2).or_else(|| caps.get(4)).and_then(|m| m.as_str().parse::<i64>().ok()) {
                    resolved_id = Some((kind, id_val, None));
                }
            }

            // 1b. Smart multi-stage search:
            //     (1) cleaned title + year, (2) cleaned title without year, (3) drop 1..=2 leading words (e.g. "Charlie Chaplin City Lights" -> "City Lights")
            if resolved_id.is_none() {
                let (cleaned_query, extracted_year) = clean_filename(&search_title);
                let effective_year = year.or(extracted_year);
                let primary_query = if cleaned_query.trim().is_empty() {
                    search_title.trim().to_string()
                } else {
                    cleaned_query
                };

                let mut candidate_queries: Vec<(String, Option<i32>)> = Vec::new();
                if let Some(y) = effective_year {
                    candidate_queries.push((primary_query.clone(), Some(y)));
                }
                candidate_queries.push((primary_query.clone(), None));

                let words: Vec<&str> = primary_query.split_whitespace().collect();
                if words.len() >= 3 {
                    for skip in 1..=2.min(words.len() - 1) {
                        let sub = words[skip..].join(" ");
                        if sub.len() >= 3 {
                            if let Some(y) = effective_year {
                                candidate_queries.push((sub.clone(), Some(y)));
                            }
                            candidate_queries.push((sub, None));
                        }
                    }
                }

                for (q_text, q_year) in candidate_queries {
                    let year_param = if let Some(y) = q_year {
                        if query_type == "tv" {
                            format!("&first_air_date_year={}", y)
                        } else {
                            format!("&year={}", y)
                        }
                    } else {
                        String::new()
                    };

                    let search_url = if is_v4 {
                        format!(
                            "https://api.themoviedb.org/3/search/{}?query={}{}",
                            query_type, urlencode(&q_text), year_param
                        )
                    } else {
                        format!(
                            "https://api.themoviedb.org/3/search/{}?api_key={}&query={}{}",
                            query_type, key_trimmed, urlencode(&q_text), year_param
                        )
                    };

                    let mut req = client.get(&search_url);
                    if is_v4 {
                        req = req.header("Authorization", format!("Bearer {}", key_trimmed));
                    }

                    match req.send().await {
                        Ok(res) => {
                            if !res.status().is_success() {
                                eprintln!("TMDb search API error status: {}", res.status());
                                continue;
                            }
                            if let Ok(parsed) = res.json::<Value>().await {
                                if let Some(results) = parsed["results"].as_array() {
                                    if !results.is_empty() {
                                        // Multi-signal candidate scoring over top 5 results (title similarity + year + poster + votes)
                                        let chosen = results
                                            .iter()
                                            .take(5)
                                            .max_by(|a, b| {
                                                let sa = score_tmdb_candidate(a, &q_text, effective_year);
                                                let sb = score_tmdb_candidate(b, &q_text, effective_year);
                                                sa.total_cmp(&sb)
                                            })
                                            .unwrap_or(&results[0]);
                                        let id = chosen["id"].as_i64().unwrap_or(0);
                                        if id > 0 {
                                            resolved_id = Some((query_type.to_string(), id, Some(chosen.clone())));
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        Err(e) => eprintln!("TMDb search request failed: {}", e),
                    }
                }
            }

            if let Some((resolved_type, id, first_opt)) = resolved_id {
                let mut synopsis = first_opt.as_ref().and_then(|f| f["overview"].as_str()).unwrap_or("").to_string();
                let mut rating = first_opt.as_ref().and_then(|f| f["vote_average"].as_f64()).unwrap_or(7.0);
                let mut poster = first_opt.as_ref().and_then(|f| f["poster_path"].as_str()).map(|p| format!("https://image.tmdb.org/t/p/w500{}", p));
                let mut backdrop = first_opt.as_ref().and_then(|f| f["backdrop_path"].as_str()).map(|b| format!("https://image.tmdb.org/t/p/original{}", b));

                let detail_url = if is_v4 {
                    format!(
                        "https://api.themoviedb.org/3/{}/{}?append_to_response=credits",
                        resolved_type, id
                    )
                } else {
                    format!(
                        "https://api.themoviedb.org/3/{}/{}?api_key={}&append_to_response=credits",
                        resolved_type, id, key_trimmed
                    )
                };
                
                let mut detail_req = client.get(&detail_url);
                if is_v4 {
                    detail_req = detail_req.header("Authorization", format!("Bearer {}", key_trimmed));
                }

                let mut directors = Vec::new();
                let mut cast = Vec::new();
                let mut genres = Vec::new();
                let mut online_runtime = None;
                let mut imdb_id = None;

                match detail_req.send().await {
                    Ok(detail_res) => {
                        let detail_status = detail_res.status();
                        if !detail_status.is_success() {
                            eprintln!("TMDb detail API error status: {}", detail_status);
                        }
                        match detail_res.json::<Value>().await {
                            Ok(detail_parsed) => {
                                if synopsis.is_empty() {
                                    if let Some(ov) = detail_parsed["overview"].as_str() {
                                        synopsis = ov.to_string();
                                    }
                                }
                                if first_opt.is_none() {
                                    if let Some(va) = detail_parsed["vote_average"].as_f64() {
                                        rating = va;
                                    }
                                }
                                if poster.is_none() {
                                    poster = detail_parsed["poster_path"].as_str().map(|p| format!("https://image.tmdb.org/t/p/w500{}", p));
                                }
                                if backdrop.is_none() {
                                    backdrop = detail_parsed["backdrop_path"].as_str().map(|b| format!("https://image.tmdb.org/t/p/original{}", b));
                                }
                                imdb_id = detail_parsed["imdb_id"].as_str().map(|s| s.to_string());
                                if let Some(genres_arr) = detail_parsed["genres"].as_array() {
                                    for g in genres_arr {
                                        if let Some(name) = g["name"].as_str() {
                                            genres.push(name.to_string());
                                        }
                                    }
                                }
                                if let Some(crew) = detail_parsed["credits"]["crew"].as_array() {
                                    for c in crew {
                                        if c["job"].as_str() == Some("Director") {
                                            if let Some(name) = c["name"].as_str() {
                                                directors.push(name.to_string());
                                            }
                                        }
                                    }
                                }
                                if let Some(cast_arr) = detail_parsed["credits"]["cast"].as_array() {
                                    for c in cast_arr.iter().take(5) {
                                        if let Some(name) = c["name"].as_str() {
                                            cast.push(name.to_string());
                                        }
                                    }
                                }
                                
                                if resolved_type == "movie" {
                                    if let Some(r_mins) = detail_parsed["runtime"].as_i64() {
                                        if r_mins > 0 {
                                            online_runtime = Some((r_mins * 60) as i32);
                                        }
                                    }
                                } else if let Some(run_times) = detail_parsed["episode_run_time"].as_array() {
                                    if !run_times.is_empty() {
                                        if let Some(rt) = run_times[0].as_i64() {
                                            if rt > 0 {
                                                online_runtime = Some((rt * 60) as i32);
                                            }
                                        }
                                    }
                                }
                            }
                            Err(e) => eprintln!("TMDb detail JSON parse error: {}", e),
                        }
                    }
                    Err(e) => eprintln!("TMDb detail network error: {}", e),
                }

                let rt_val = ((rating * 10.0) as i32).clamp(0, 100);
                let rt_score = Some(format!("{}%", rt_val));
                let imdb_score = Some(format!("{:.1}", rating));

                return OnlineMetadata {
                    synopsis: if synopsis.is_empty() { "No description available.".to_string() } else { synopsis },
                    rating,
                    poster_path: poster,
                    backdrop_path: backdrop,
                    directors,
                    cast,
                    genres,
                    runtime: online_runtime,
                    rt_score,
                    imdb_score,
                    imdb_id,
                };
            } else {
                eprintln!("TMDb search returned no results for title: {}", search_title);
            }
        }
    }

    // 2. Try TVmaze for TV Shows and Episodes (No Key Required)
    if media_type == "TVShow" || media_type == "Episode" {
        if let Some(meta) = fetch_tvmaze_metadata(&search_title, year).await {
            return meta;
        }
    }

    // 3. Try Jikan for Anime (No Key Required)
    if media_type == "Anime" {
        if let Some(meta) = fetch_jikan_metadata(title, year).await {
            return meta;
        }
    }

    // 4. High quality Local Offline simulation for development and fallback
    let title_l = title.to_lowercase();
    if title_l.contains("matrix") {
        OnlineMetadata {
            synopsis: "When a beautiful stranger leads computer hacker Neo to a forbidding underworld, he discovers the shocking truth--the life he knows is the elaborate deception of an evil cyber-intelligence.".to_string(),
            rating: 8.7,
            poster_path: Some("https://image.tmdb.org/t/p/w500/f89U3wzqrjVnH5bZbhjH5wIJY65.jpg".to_string()),
            backdrop_path: Some("https://image.tmdb.org/t/p/original/o861SBFmUBu7kFw24Ju47vbbK5Z.jpg".to_string()),
            directors: vec!["Lana Wachowski".to_string(), "Lilly Wachowski".to_string()],
            cast: vec!["Keanu Reeves".to_string(), "Laurence Fishburne".to_string(), "Carrie-Anne Moss".to_string()],
            genres: vec!["Action".to_string(), "Science Fiction".to_string()],
            runtime: Some(8160),
            rt_score: Some("88%".to_string()),
            imdb_score: Some("8.7".to_string()),
            imdb_id: None,
        }
    } else if title_l.contains("interstellar") {
        OnlineMetadata {
            synopsis: "The adventures of a group of explorers who make use of a newly discovered wormhole to surpass the limitations on human space travel and conquer the vast distances involved in an interstellar voyage.".to_string(),
            rating: 8.7,
            poster_path: Some("https://image.tmdb.org/t/p/w500/gEU2Q0j325SL7bX34huYwRjHjxt.jpg".to_string()),
            backdrop_path: Some("https://image.tmdb.org/t/p/original/rAiw1as3jK4BrK5zQn5469gJbo2.jpg".to_string()),
            directors: vec!["Christopher Nolan".to_string()],
            cast: vec!["Matthew McConaughey".to_string(), "Anne Hathaway".to_string(), "Jessica Chastain".to_string()],
            genres: vec!["Science Fiction".to_string(), "Drama".to_string(), "Adventure".to_string()],
            runtime: Some(10140),
            rt_score: Some("73%".to_string()),
            imdb_score: Some("8.7".to_string()),
            imdb_id: None,
        }
    } else if title_l.contains("inception") {
        OnlineMetadata {
            synopsis: "Cobb, a skilled thief who steals valuable secrets from deep within the subconscious during the dream state, is offered a chance to have his history erased as payment for a task considered to be impossible: inception.".to_string(),
            rating: 8.8,
            poster_path: Some("https://image.tmdb.org/t/p/w500/o0j46df7j51tIVjLL27w5L97q0s.jpg".to_string()),
            backdrop_path: Some("https://image.tmdb.org/t/p/original/s3Tzczdf3UEuHG2t646Uo55U6B2.jpg".to_string()),
            directors: vec!["Christopher Nolan".to_string()],
            cast: vec!["Leonardo DiCaprio".to_string(), "Joseph Gordon-Levitt".to_string(), "Elliot Page".to_string()],
            genres: vec!["Action".to_string(), "Science Fiction".to_string(), "Adventure".to_string()],
            runtime: Some(8880),
            rt_score: Some("87%".to_string()),
            imdb_score: Some("8.8".to_string()),
            imdb_id: None,
        }
    } else if title_l.contains("blade runner") {
        OnlineMetadata {
            synopsis: "A new blade runner, LAPD Officer K, unearths a long-buried secret that has the potential to plunge what's left of society into chaos.".to_string(),
            rating: 8.0,
            poster_path: Some("https://image.tmdb.org/t/p/w500/gajva2L0r44Z1G4pyJZv4Z2kHSJ.jpg".to_string()),
            backdrop_path: Some("https://image.tmdb.org/t/p/original/ilR6g8588v6nCNg2958uVj44jCl.jpg".to_string()),
            directors: vec!["Denis Villeneuve".to_string()],
            cast: vec!["Ryan Gosling".to_string(), "Harrison Ford".to_string(), "Ana de Armas".to_string()],
            genres: vec!["Science Fiction".to_string(), "Drama".to_string()],
            runtime: Some(9840),
            rt_score: Some("88%".to_string()),
            imdb_score: Some("8.0".to_string()),
            imdb_id: None,
        }
    } else {
        // Generic fallback values
        let display_genres = if media_type == "Documentary" {
            vec!["Documentary".to_string()]
        } else if media_type == "Anime" {
            vec!["Animation".to_string(), "Fantasy".to_string()]
        } else {
            vec!["Drama".to_string()]
        };

        let fallback_rating = 7.2;
        let rt_val = ((fallback_rating * 10.0) as i32).clamp(0, 100);
        let rt_score = Some(format!("{}%", rt_val));
        let imdb_score = Some(format!("{:.1}", fallback_rating));

        OnlineMetadata {
            synopsis: format!("A fascinating {} titled {} released in {:?}.", media_type, title, year.unwrap_or(2026)),
            rating: fallback_rating,
            poster_path: None,
            backdrop_path: None,
            directors: vec!["Alan Smithee".to_string()],
            cast: vec!["John Doe".to_string(), "Jane Smith".to_string()],
            genres: display_genres,
            runtime: None,
            rt_score,
            imdb_score,
            imdb_id: None,
        }
    }
}

pub struct ScannedVideo {
    pub file_path: String,
    pub file_size: i64,
    pub duration: i32,
    pub resolution: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub title: String,
    pub year: Option<i32>,
    pub media_type: String,
    pub checksum: String,
}

pub struct ScannedSubtitle {
    pub file_path: String,
    pub language: String,
    pub subtitle_type: String,
}

/// Recursively find files in a directory matching specific extensions.
/// Skips symlinks and caps recursion depth at 64 to prevent circular-symlink stack overflows.
pub fn walk_dir(dir: &Path, extensions: &[&str], files: &mut Vec<PathBuf>) {
    walk_dir_bounded(dir, extensions, files, 0);
}

fn walk_dir_bounded(dir: &Path, extensions: &[&str], files: &mut Vec<PathBuf>, depth: usize) {
    if depth > 64 {
        return;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue; };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                walk_dir_bounded(&path, extensions, files, depth + 1);
            } else if ft.is_file() {
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    if extensions.contains(&ext.to_lowercase().as_str()) {
                        files.push(path);
                    }
                }
            }
        }
    }
}

/// Compute a fast SHA-256 fingerprint of path + exact file size for initial scan indexing.
pub fn compute_fast_checksum(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    if let Ok(metadata) = fs::metadata(path) {
        let size = metadata.len();
        let mut hasher = Sha256::new();
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update(size.to_be_bytes());
        let digest = hasher.finalize();
        return digest.iter().map(|b| format!("{:02x}", b)).collect();
    }
    "".to_string()
}

/// Calculate a multi-offset SHA-256 content checksum (first 1MB + middle 1MB + last 1MB + file size)
/// to eliminate false-positive collisions on files sharing an identical intro/header.
pub fn calculate_real_checksum(path: &Path) -> Result<String, std::io::Error> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Seek, SeekFrom};

    let mut file = fs::File::open(path)?;
    let file_size = file.metadata()?.len();
    let chunk_size: usize = 1024 * 1024; // 1 MB
    let mut buffer = vec![0u8; chunk_size];
    let mut hasher = Sha256::new();

    // 1. Head 1 MB
    let n = file.read(&mut buffer)?;
    hasher.update(&buffer[..n]);

    // 2. Middle 1 MB (if file > 2 MB)
    if file_size > (chunk_size as u64) * 2 {
        let mid_offset = (file_size / 2).saturating_sub((chunk_size / 2) as u64);
        if file.seek(SeekFrom::Start(mid_offset)).is_ok() {
            let m = file.read(&mut buffer)?;
            hasher.update(&buffer[..m]);
        }
    }

    // 3. Tail 1 MB (if file > 1 MB)
    if file_size > chunk_size as u64 {
        let tail_offset = file_size.saturating_sub(chunk_size as u64);
        if file.seek(SeekFrom::Start(tail_offset)).is_ok() {
            let t = file.read(&mut buffer)?;
            hasher.update(&buffer[..t]);
        }
    }

    hasher.update(file_size.to_be_bytes());
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{:02x}", b)).collect())
}

pub struct ExtractedFileMetadata {
    pub duration: i32,
    pub resolution: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub video_bitrate: Option<i64>,
    pub frame_rate: Option<f64>,
    pub audio_channels: Option<i32>,
    pub audio_language: Option<String>,
    pub audio_tracks: Option<String>,
    pub embedded_subtitles: Option<String>,
    pub color_space: String,
    pub color_transfer: String,
    pub color_primaries: String,
    pub video_profile: String,
    pub video_level: i64,
    pub audio_sample_rate: String,
}

/// Extract media metadata and perform video/audio telemetry analysis using ffprobe
pub async fn extract_metadata(path: &Path) -> ExtractedFileMetadata {
    let mut duration = 300;
    let mut resolution = "1080p".to_string();
    let mut video_codec = "h264".to_string();
    let mut audio_codec = "aac".to_string();
    let mut video_bitrate = None;
    let mut frame_rate = None;
    let mut audio_channels = None;
    let mut audio_language = None;
    let mut audio_tracks = Vec::new();
    let mut embedded_subtitles = Vec::new();
    let mut color_space = "unknown".to_string();
    let mut color_transfer = "unknown".to_string();
    let mut color_primaries = "unknown".to_string();
    let mut video_profile = "unknown".to_string();
    let mut video_level = 0;
    let mut audio_sample_rate = "unknown".to_string();

    let path_str = path.to_string_lossy();
    
    // Execute ffprobe via the media_engine module
    let parsed_res = crate::media_engine::run_ffprobe_json(&path_str).await;

    if let Ok(parsed) = parsed_res {
                    // Extract duration
                    if let Some(duration_str) = parsed["format"]["duration"].as_str() {
                        if let Ok(dur_f) = duration_str.parse::<f64>() {
                            duration = dur_f as i32;
                        }
                    } else if let Some(duration_num) = parsed["format"]["duration"].as_f64() {
                        duration = duration_num as i32;
                    }

                    // Extract format bitrate
                    if let Some(bitrate_str) = parsed["format"]["bit_rate"].as_str() {
                        video_bitrate = bitrate_str.parse::<i64>().ok();
                    }

                    // Extract streams (video, audio, subtitle)
                    if let Some(streams) = parsed["streams"].as_array() {
                        let mut width = 0;
                        let mut height = 0;
                        let mut found_primary_video = false;
                        for stream in streams {
                            let codec_type = stream["codec_type"].as_str().unwrap_or("");
                            let codec_name = stream["codec_name"].as_str().unwrap_or("unknown");
                            let is_attached_pic = stream["disposition"]["attached_pic"].as_i64().unwrap_or(0) == 1;
                            if codec_type == "video" && !is_attached_pic && !found_primary_video {
                                found_primary_video = true;
                                video_codec = codec_name.to_string();
                                width = stream["width"].as_i64().unwrap_or(0);
                                height = stream["height"].as_i64().unwrap_or(0);
                                
                                // Frame rate parsing
                                if let Some(fr_str) = stream["r_frame_rate"].as_str() {
                                    frame_rate = parse_frame_rate(fr_str);
                                }

                                color_space = stream["color_space"].as_str().unwrap_or("unknown").to_string();
                                color_transfer = stream["color_transfer"].as_str().unwrap_or("unknown").to_string();
                                color_primaries = stream["color_primaries"].as_str().unwrap_or("unknown").to_string();
                                video_profile = stream["profile"].as_str().unwrap_or("unknown").to_string();
                                video_level = stream["level"].as_i64().unwrap_or(0);
                            } else if codec_type == "audio" {
                                audio_codec = codec_name.to_string();
                                audio_channels = stream["channels"].as_i64().map(|c| c as i32);
                                let lang = stream["tags"]["language"].as_str().unwrap_or("und");
                                audio_language = Some(lang.to_string());
                                audio_sample_rate = stream["sample_rate"].as_str().unwrap_or("unknown").to_string();
                                
                                let track_desc = format!("{} ({}ch)", lang, stream["channels"].as_i64().unwrap_or(2));
                                audio_tracks.push(track_desc);
                            } else if codec_type == "subtitle" {
                                let lang = stream["tags"]["language"].as_str().unwrap_or("und");
                                let sub_desc = format!("{} ({})", lang, codec_name);
                                embedded_subtitles.push(sub_desc);
                            }
                        }

                        if width > 0 && height > 0 {
                            if width >= 3840 {
                                resolution = "4K".to_string();
                            } else if width >= 1920 {
                                resolution = "1080p".to_string();
                            } else if width >= 1280 {
                                resolution = "720p".to_string();
                            } else {
                                resolution = format!("{}p", height);
                            }
                        }
                    }
    } else if let Ok(univ) = crate::media_engine::probe_universal_media(&path_str).await {
        // Bundled `ffmpeg -i` fallback when `ffprobe` is not installed — reads exact container duration & streams
        if univ.container.duration_sec > 0.0 {
            duration = univ.container.duration_sec.round() as i32;
        } else {
            duration = 0;
        }
        if univ.container.bitrate > 0 {
            video_bitrate = Some(univ.container.bitrate);
        }
        if let Some(v) = univ.video_streams.first() {
            video_codec = v.codec_name.clone();
            video_profile = v.profile.clone();
            video_level = v.level;
            frame_rate = Some(v.frame_rate);
            color_space = v.color_space.clone();
            color_transfer = v.color_transfer.clone();
            color_primaries = v.color_primaries.clone();
            resolution = if v.height >= 2000 {
                "4K".to_string()
            } else if v.height >= 1000 {
                "1080p".to_string()
            } else if v.height >= 680 {
                "720p".to_string()
            } else if v.height > 0 {
                format!("{}p", v.height)
            } else {
                "unknown".to_string()
            };
        }
        if let Some(a) = univ.audio_streams.first() {
            audio_codec = a.codec_name.clone();
            audio_channels = Some(a.channels as i32);
            audio_language = Some(a.language.clone());
            audio_sample_rate = format!("{} Hz", a.sample_rate);
        }
        for a in &univ.audio_streams {
            audio_tracks.push(format!("{} ({})", a.language, a.codec_name));
        }
        for s in &univ.subtitle_streams {
            embedded_subtitles.push(format!("{} ({})", s.language, s.codec_name));
        }
    } else {
        // Neither ffprobe nor bundled ffmpeg could read the file: mark duration = 0 so it surfaces in the "Troubled" tab
        // instead of inventing a fake bitrate-estimated duration (which caused 10h+ estimates on high-bitrate BluRay episodes).
        duration = 0;
        resolution = "unknown".to_string();
        video_codec = "unknown".to_string();
        audio_codec = "unknown".to_string();
    }

    let audio_tracks_str = if audio_tracks.is_empty() { None } else { Some(audio_tracks.join(", ")) };
    let embedded_subs_str = if embedded_subtitles.is_empty() { None } else { Some(embedded_subtitles.join(", ")) };

    ExtractedFileMetadata {
        duration,
        resolution,
        video_codec,
        audio_codec,
        video_bitrate,
        frame_rate,
        audio_channels,
        audio_language,
        audio_tracks: audio_tracks_str,
        embedded_subtitles: embedded_subs_str,
        color_space,
        color_transfer,
        color_primaries,
        video_profile,
        video_level,
        audio_sample_rate,
    }
}

fn is_combining_mark(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

fn is_roman_numeral_token(word_upper: &str) -> bool {
    matches!(
        word_upper,
        "II" | "III" | "IV" | "VI" | "VII" | "VIII" | "IX" | "XI" | "XII" | "XIII" | "XIV" | "XV"
    )
}

/// Title-cases a string while:
/// - Preserving macOS NFD combining diacritics (so `Ame\u{0301}lie` stays `Amélie`, never `AméLie`)
/// - Keeping English contractions/possessives lowercase (`Schindler's`, `Don't`, `We're`)
/// - Keeping standalone Roman numerals uppercase (`Part II`, `Rocky III`, `Episode IV`)
pub fn capitalize_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let chars: Vec<char> = title.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        // Collect a word token (letters, digits, combining marks, and internal apostrophes)
        if chars[i].is_alphanumeric() {
            let word_start = i;
            let mut word = String::new();
            while i < len && (chars[i].is_alphanumeric() || is_combining_mark(chars[i])) {
                word.push(chars[i]);
                i += 1;
            }
            let word_upper = word.to_uppercase();
            if is_roman_numeral_token(&word_upper) {
                out.push_str(&word_upper);
            } else {
                // Check if this word immediately follows an English apostrophe contraction/possessive
                let preceded_by_apos = word_start >= 2
                    && matches!(chars[word_start - 1], '\'' | '\u{2019}')
                    && chars[word_start - 2].is_alphanumeric();
                let word_lower = word.to_lowercase();
                let is_en_suffix = preceded_by_apos
                    && matches!(word_lower.as_str(), "s" | "t" | "re" | "ve" | "ll" | "d" | "m");

                if is_en_suffix {
                    out.push_str(&word_lower);
                } else {
                    let mut wchars = word_lower.chars();
                    if let Some(first) = wchars.next() {
                        out.extend(first.to_uppercase());
                        out.extend(wchars);
                    }
                }
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

fn re_spaces() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\s+").unwrap())
}

fn re_tech_cut() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::Regex::new(
            r"(?i)\b(2160p|1080p|720p|576p|480p|4k|uhd|brrip|bdrip|bluray|blu-ray|webrip|web-dl|webdl|dvdrip|hdtv|hdcam|remux|x264|x265|h\.?264|h\.?265|hevc|avc|av1|vp9|xvid|divx|10bit|8bit|hdr10\+?|hdr|dovi|dv|yify|yts|rarbg|aac|dts(?:-hd)?|truehd|atmos|ac3|eac3|ddp?5\.?1|flac|opus|multi|truefrench|french|vostfr|subfrench|vff|vfq|vf|dubbed|dual\.?audio|nf|amzn|dsnp|atvp|hmax|hulu|extended|unrated|remastered|directors?\.?cut|criterion|proper|repack|internal|cd[1-4]|disc\.?[1-4])\b"
        ).unwrap()
    })
}

/// Extracts an embedded Plex/Jellyfin/Radarr database ID from a filename
/// (e.g. `{tmdb-901}` -> `"tmdb:901"`, `[imdb-tt0098936]` -> `"tt0098936"`).
pub fn extract_embedded_external_id(raw: &str) -> Option<String> {
    static RE_TMDB_TAG: OnceLock<regex::Regex> = OnceLock::new();
    static RE_IMDB_TAG: OnceLock<regex::Regex> = OnceLock::new();
    let re_tmdb = RE_TMDB_TAG.get_or_init(|| {
        regex::Regex::new(r"(?i)[\{\[]\s*tmdb(?:id)?[-=:]\s*(\d+)\s*[\}\]]").unwrap()
    });
    if let Some(c) = re_tmdb.captures(raw) {
        return Some(format!("tmdb:{}", &c[1]));
    }
    let re_imdb = RE_IMDB_TAG.get_or_init(|| {
        regex::Regex::new(r"(?i)[\{\[]\s*imdb(?:id)?[-=:]\s*(tt\d+)\s*[\}\]]").unwrap()
    });
    if let Some(c) = re_imdb.captures(raw) {
        return Some(c[1].to_lowercase());
    }
    None
}

/// Strips website prefixes, embedded ID tags, and bracketed release/CRC32 groups,
/// returning `(cleaned_text, bracketed_year_opt, had_fansub_bracket)`.
fn pre_sanitize_filename(filename: &str) -> (String, Option<i32>, bool) {
    use chrono::Datelike;
    let max_year = chrono::Utc::now().year() + 1;

    static RE_EMBEDDED_IDS: OnceLock<regex::Regex> = OnceLock::new();
    static RE_SITE_PREFIX: OnceLock<regex::Regex> = OnceLock::new();
    static RE_BRACKET_YEAR: OnceLock<regex::Regex> = OnceLock::new();
    static RE_SQUARE_BRACKETS: OnceLock<regex::Regex> = OnceLock::new();

    let mut s = filename.to_string();

    // 1. Strip embedded ID tags ({tmdb-901}, [imdb-tt0098936], [tvdbid-12345])
    let re_ids = RE_EMBEDDED_IDS.get_or_init(|| {
        regex::Regex::new(r"(?i)[\{\[]\s*(?:tmdb|imdb|tvdb)(?:id)?[-=:]\s*[a-z0-9]+\s*[\}\]]").unwrap()
    });
    s = re_ids.replace_all(&s, " ").into_owned();

    // 2. Strip leading website / torrent portal watermarks (e.g. "www.Cpasbien.pw - ", "YTS.MX - ")
    let re_site = RE_SITE_PREFIX.get_or_init(|| {
        regex::Regex::new(r"(?i)^\s*(?:\[?\s*(?:www\.[a-z0-9.-]+\.[a-z]{2,}|yts\.[a-z]{2,})\s*\]?\s*[-_·:]?\s*)+").unwrap()
    });
    s = re_site.replace_all(&s, "").into_owned();

    // 3. Detect if filename starts with a fansub group bracket like `[SubsPlease]`
    let trimmed_start = s.trim_start();
    let had_fansub_bracket = trimmed_start.starts_with('[')
        && !trimmed_start[1..].chars().take(4).all(|c| c.is_ascii_digit());

    // 4. Extract any valid year inside `[1997]` before stripping square brackets
    let re_by = RE_BRACKET_YEAR.get_or_init(|| regex::Regex::new(r"\[\s*(19\d{2}|20\d{2})\s*\]").unwrap());
    let bracket_year = re_by
        .captures_iter(&s)
        .filter_map(|c| c.get(1)?.as_str().parse::<i32>().ok())
        .filter(|&y| (1900..=max_year).contains(&y))
        .last();

    // 5. Strip all `[...]` release-group / CRC32 / edition brackets
    let re_sq = RE_SQUARE_BRACKETS.get_or_init(|| regex::Regex::new(r"\[[^\]]*\]").unwrap());
    s = re_sq.replace_all(&s, " ").into_owned();

    (s.trim().to_string(), bracket_year, had_fansub_bracket)
}

fn clean_filename(filename: &str) -> (String, Option<i32>) {
    use chrono::Datelike;
    let max_year = chrono::Utc::now().year() + 1;
    let (sanitized, bracket_year, _) = pre_sanitize_filename(filename);

    // Match parenthesized years `(1931)` first, then any non-digit-bounded 4-digit year (handles `2049.2017` and `Lights1931`)
    static RE_PAREN_YEAR: OnceLock<regex::Regex> = OnceLock::new();
    static RE_YEAR: OnceLock<regex::Regex> = OnceLock::new();
    let re_paren = RE_PAREN_YEAR.get_or_init(|| regex::Regex::new(r"\(\s*(19\d{2}|20\d{2})\s*\)").unwrap());
    let re_year = RE_YEAR.get_or_init(|| regex::Regex::new(r"19\d{2}|20\d{2}").unwrap());

    let mut year = bracket_year;
    let mut split_index = sanitized.len();

    // Priority 1: Last valid parenthesized year `(1931)` / `(2017)`
    let paren_matches: Vec<(usize, i32)> = re_paren
        .captures_iter(&sanitized)
        .filter_map(|c| {
            let full = c.get(0)?;
            let y = c.get(1)?.as_str().parse::<i32>().ok()?;
            if (1900..=max_year).contains(&y) { Some((full.start(), y)) } else { None }
        })
        .collect();

    if let Some(&(pos, y_val)) = paren_matches.last() {
        year = Some(y_val);
        if pos > 0 && !sanitized[..pos].trim().is_empty() {
            split_index = pos;
        }
    } else {
        // Priority 2: Last valid bare/glued year `1900..=max_year` (not adjacent to another digit)
        let bytes = sanitized.as_bytes();
        let bare_matches: Vec<(usize, i32)> = re_year
            .find_iter(&sanitized)
            .filter_map(|m| {
                let prev_is_digit = m.start() > 0 && bytes[m.start() - 1].is_ascii_digit();
                let next_is_digit = m.end() < bytes.len() && bytes[m.end()].is_ascii_digit();
                if prev_is_digit || next_is_digit {
                    return None;
                }
                let y = m.as_str().parse::<i32>().ok()?;
                if (1900..=max_year).contains(&y) { Some((m.start(), y)) } else { None }
            })
            .collect();

        if let Some(&(pos, y_val)) = bare_matches.last() {
            // Never split at index 0 if that would wipe out a year-titled movie like `1917.mkv`
            if pos > 0 && !sanitized[..pos].trim().is_empty() {
                year = Some(y_val);
                split_index = pos;
            }
        }
    }

    let mut title = sanitized[..split_index].to_string();
    // Remove remaining empty or parenthesized release junk like `(1080p)` or `(FRENCH)`
    static RE_PARENS: OnceLock<regex::Regex> = OnceLock::new();
    let re_parens = RE_PARENS.get_or_init(|| regex::Regex::new(r"\([^\)]*\)").unwrap());
    title = re_parens.replace_all(&title, " ").into_owned();
    title = title.replace(['.', '_'], " ");

    // Cut at the FIRST technical/language/edition tag (also drops trailing `-SPARKS`/`-FLUX` release groups)
    if let Some(m) = re_tech_cut().find(&title) {
        if m.start() > 0 && !title[..m.start()].trim().is_empty() {
            title.truncate(m.start());
        } else {
            title = re_tech_cut().replace_all(&title, " ").into_owned();
        }
    }

    let mut cleaned_title = String::new();
    let chars: Vec<char> = title.chars().collect();
    for i in 0..chars.len() {
        let c = chars[i];
        if c.is_alphanumeric() || is_combining_mark(c) || c.is_whitespace() {
            cleaned_title.push(c);
        } else if matches!(c, '\'' | '\u{2019}' | '-' | '&' | '!') {
            let prev_is_word = i > 0 && (chars[i - 1].is_alphanumeric() || is_combining_mark(chars[i - 1]));
            let next_is_word = i + 1 < chars.len() && chars[i + 1].is_alphanumeric();
            if prev_is_word && (next_is_word || c == '!') {
                cleaned_title.push(c);
            } else {
                cleaned_title.push(' ');
            }
        } else {
            cleaned_title.push(' ');
        }
    }

    let final_title = re_spaces()
        .replace_all(&cleaned_title, " ")
        .trim()
        .trim_matches('-')
        .trim()
        .to_string();

    (capitalize_title(&final_title), year)
}

/// Parses TV show, miniseries, and anime episode filenames into `(show_name, normalized_se, ep_name)`.
/// Handles `S01E02`, `S1E2`, `S01E01E02`, `S01E01-E02`, `S01E01-02`, `1x01`, `Season 1 Episode 2`,
/// `Part 01`, `Episode 04`, `Ep03`, and anime fansub `- 012`.
fn clean_tv_filename(filename: &str, anime_context: bool) -> Option<(String, String, String)> {
    let (sanitized, _, had_fansub_bracket) = pre_sanitize_filename(filename);

    // 1. Standard SxxExx (with optional multi-episode E02 / -E02 / -02)
    static RE_SXXEXX: OnceLock<regex::Regex> = OnceLock::new();
    // 2. NxNN (e.g. 1x01, 02x14)
    static RE_NXNN: OnceLock<regex::Regex> = OnceLock::new();
    // 3. Season X Episode Y
    static RE_SEASON_EP: OnceLock<regex::Regex> = OnceLock::new();
    // 4. Miniseries / Doc parts: Part 01, Episode 04, Ep03
    static RE_PART_EP: OnceLock<regex::Regex> = OnceLock::new();
    // 5. Anime fansub absolute numbering: `Cowboy Bebop - 01`
    static RE_ANIME_ABS: OnceLock<regex::Regex> = OnceLock::new();

    let re_sxxexx = RE_SXXEXX.get_or_init(|| {
        regex::Regex::new(r"(?i)(?:^|[^a-z0-9])s(\d{1,2})e(\d{1,3})(?:[- ]?e(\d{1,3})|-(\d{1,3}))?(?:[^a-z0-9]|$)").unwrap()
    });
    let re_nxnn = RE_NXNN.get_or_init(|| {
        regex::Regex::new(r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})(?:[^a-z0-9]|$)").unwrap()
    });
    let re_season_ep = RE_SEASON_EP.get_or_init(|| {
        regex::Regex::new(r"(?i)\bseason[\s._-]*(\d{1,2})[\s._-]*episode[\s._-]*(\d{1,3})\b").unwrap()
    });
    let re_part_ep = RE_PART_EP.get_or_init(|| {
        regex::Regex::new(r"(?i)\b(?:episode|ep\.?|part)[\s._-]*0*(\d{1,3})\b").unwrap()
    });
    let re_anime_abs = RE_ANIME_ABS.get_or_init(|| {
        regex::Regex::new(r"\s+-\s+0*(\d{1,3})(?:\s|$|\()").unwrap()
    });

    let matched: Option<(usize, usize, String)> = if let Some(c) = re_sxxexx.captures(&sanitized) {
        let full = c.get(0).unwrap();
        let s: u32 = c[1].parse().ok()?;
        let e1: u32 = c[2].parse().ok()?;
        let se = if let Some(e2_m) = c.get(3).or_else(|| c.get(4)) {
            let e2: u32 = e2_m.as_str().parse().ok()?;
            format!("S{:02}E{:02}-E{:02}", s, e1, e2)
        } else {
            format!("S{:02}E{:02}", s, e1)
        };
        Some((full.start(), full.end(), se))
    } else if let Some(c) = re_nxnn.captures(&sanitized) {
        let full = c.get(0).unwrap();
        let s: u32 = c[1].parse().ok()?;
        let e: u32 = c[2].parse().ok()?;
        Some((full.start(), full.end(), format!("S{:02}E{:02}", s, e)))
    } else if let Some(c) = re_season_ep.captures(&sanitized) {
        let full = c.get(0).unwrap();
        let s: u32 = c[1].parse().ok()?;
        let e: u32 = c[2].parse().ok()?;
        Some((full.start(), full.end(), format!("S{:02}E{:02}", s, e)))
    } else if let Some(c) = re_part_ep.captures(&sanitized) {
        let full = c.get(0).unwrap();
        let e: u32 = c[1].parse().ok()?;
        Some((full.start(), full.end(), format!("S01E{:02}", e)))
    } else if (anime_context || had_fansub_bracket) && re_anime_abs.is_match(&sanitized) {
        let c = re_anime_abs.captures(&sanitized)?;
        let full = c.get(0).unwrap();
        let e: u32 = c[1].parse().ok()?;
        Some((full.start(), full.end(), format!("S01E{:02}", e)))
    } else {
        None
    };

    let (idx_start, idx_end, se_str) = matched?;

    // Clean show name: strip trailing `(1990)` / year / dashes so all episodes group into one Show folder
    let raw_show = sanitized[..idx_start].trim();
    let (show_name, _) = if raw_show.is_empty() {
        (String::new(), None)
    } else {
        clean_filename(raw_show)
    };

    // Clean episode title after SxxExx marker: strip parens, cut at first technical tag (case-insensitive)
    let mut ep_raw = sanitized[idx_end..].to_string();
    static RE_PARENS_EP: OnceLock<regex::Regex> = OnceLock::new();
    let re_parens = RE_PARENS_EP.get_or_init(|| regex::Regex::new(r"\([^\)]*\)").unwrap());
    ep_raw = re_parens.replace_all(&ep_raw, " ").into_owned();
    ep_raw = ep_raw.replace(['.', '_'], " ");

    if let Some(m) = re_tech_cut().find(&ep_raw) {
        ep_raw.truncate(m.start());
    }

    let mut cleaned_ep = String::new();
    for c in ep_raw.chars() {
        if c.is_alphanumeric() || is_combining_mark(c) || c.is_whitespace() || matches!(c, '\'' | '\u{2019}' | '-') {
            cleaned_ep.push(c);
        } else {
            cleaned_ep.push(' ');
        }
    }

    let ep_trimmed = re_spaces()
        .replace_all(&cleaned_ep, " ")
        .trim()
        .trim_matches('-')
        .trim()
        .to_string();
    let ep_name = if ep_trimmed.is_empty() {
        String::new()
    } else {
        capitalize_title(&ep_trimmed)
    };

    Some((show_name, se_str, ep_name))
}

fn is_season_folder_name(name: &str) -> bool {
    static RE_SEASON_DIR: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE_SEASON_DIR.get_or_init(|| regex::Regex::new(r"(?i)^(?:season\s*\d+|s\d{1,2}|specials)$").unwrap());
    re.is_match(name.trim())
}

fn is_generic_filename(cleaned_title: &str) -> bool {
    let lower = cleaned_title.trim().to_lowercase();
    lower.is_empty()
        || matches!(
            lower.as_str(),
            "movie" | "film" | "video" | "video ts" | "main" | "disc 1" | "disc 2" | "cd1" | "cd2" | "unknown"
        )
}

/// Parse filename (with parent-folder context) to retrieve `(Title, Year, MediaType)`.
pub fn parse_filename(path: &Path) -> (String, Option<i32>, String) {
    let filename = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Unknown");
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let grandparent_name = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let folder_chain_lower = format!("{} {}", parent_name.to_lowercase(), grandparent_name.to_lowercase());
    let anime_folder_ctx = folder_chain_lower.contains("anime");

    // 1. Check TV / Miniseries / Anime episode patterns FIRST (so "Trailer Park Boys S01E01" is Episode, not Trailer)
    if let Some((mut show_name, se_str, ep_name)) = clean_tv_filename(filename, anime_folder_ctx) {
        if show_name.is_empty() {
            // Inherit show name from parent folder (skipping `Season 1` / `S01` to read grandparent)
            let show_dir = if is_season_folder_name(parent_name) && !grandparent_name.is_empty() {
                grandparent_name
            } else {
                parent_name
            };
            if !show_dir.is_empty() && !matches!(show_dir.to_lowercase().as_str(), "tv" | "shows" | "series" | "movies" | "media") {
                let (dir_title, _) = clean_filename(show_dir);
                show_name = dir_title;
            }
        }
        let title = if show_name.is_empty() && ep_name.is_empty() {
            se_str
        } else if show_name.is_empty() {
            format!("{} - {}", se_str, ep_name)
        } else if ep_name.is_empty() {
            format!("{} - {}", show_name, se_str)
        } else {
            format!("{} - {} - {}", show_name, se_str, ep_name)
        };
        return (title, None, "Episode".to_string());
    }

    // 2. Word-boundary & folder-aware station identity / genre markers
    static RE_BUMPER: OnceLock<regex::Regex> = OnceLock::new();
    static RE_STATION_ID: OnceLock<regex::Regex> = OnceLock::new();
    static RE_TRAILER: OnceLock<regex::Regex> = OnceLock::new();
    static RE_COMMERCIAL: OnceLock<regex::Regex> = OnceLock::new();
    static RE_DOC: OnceLock<regex::Regex> = OnceLock::new();
    static RE_EDU: OnceLock<regex::Regex> = OnceLock::new();
    static RE_ANIME: OnceLock<regex::Regex> = OnceLock::new();
    static RE_MVID: OnceLock<regex::Regex> = OnceLock::new();

    let parent_lower = parent_name.to_lowercase();
    let media_type = if RE_BUMPER.get_or_init(|| regex::Regex::new(r"(?i)\bbumpers?\b").unwrap()).is_match(filename)
        || matches!(parent_lower.as_str(), "bumpers" | "bumper")
    {
        "Bumper".to_string()
    } else if RE_STATION_ID.get_or_init(|| regex::Regex::new(r"(?i)\bstation[_ -]?id\b").unwrap()).is_match(filename)
        || matches!(parent_lower.as_str(), "stationid" | "station_id" | "station-id")
    {
        "StationID".to_string()
    } else if RE_TRAILER.get_or_init(|| regex::Regex::new(r"(?i)\btrailers?\b").unwrap()).is_match(filename)
        || matches!(parent_lower.as_str(), "trailers" | "extras" | "featurettes")
    {
        "Trailer".to_string()
    } else if RE_COMMERCIAL.get_or_init(|| regex::Regex::new(r"(?i)\b(?:commercials?|advertisements?)\b").unwrap()).is_match(filename)
        || matches!(parent_lower.as_str(), "commercials" | "ads")
    {
        "Commercial".to_string()
    } else if RE_DOC.get_or_init(|| regex::Regex::new(r"(?i)\bdocumentar(?:y|ies)\b").unwrap()).is_match(filename)
        || folder_chain_lower.contains("documentar")
    {
        "Documentary".to_string()
    } else if RE_EDU.get_or_init(|| regex::Regex::new(r"(?i)\beducational\b").unwrap()).is_match(filename)
        || folder_chain_lower.contains("educational")
    {
        "Educational".to_string()
    } else if RE_ANIME.get_or_init(|| regex::Regex::new(r"(?i)\banime\b").unwrap()).is_match(filename)
        || anime_folder_ctx
    {
        "Anime".to_string()
    } else if RE_MVID.get_or_init(|| regex::Regex::new(r"(?i)\bmusic[_ -]?videos?\b").unwrap()).is_match(filename) {
        "MusicVideo".to_string()
    } else {
        "Movie".to_string()
    };

    let (mut title, mut year) = clean_filename(filename);

    // 3. Parent-folder fallback when filename is generic (e.g. `/Movies/City Lights (1931)/movie.mkv`)
    if is_generic_filename(&title) && !parent_name.is_empty()
        && !matches!(parent_lower.as_str(), "movies" | "films" | "media" | "videos" | "downloads" | "documentaries")
    {
        let (dir_title, dir_year) = clean_filename(parent_name);
        if !dir_title.is_empty() {
            title = dir_title;
            year = year.or(dir_year);
        }
    }

    if title.is_empty() {
        title = filename.to_string();
    }

    (title, year, media_type)
}

/// Unified quality score wrapper — delegates directly to `media_engine::compute_quality_score_unified`
/// so Pass 1 (fast ffprobe), Pass 2 (deep verification), Library badges, and Inspector VQS all use
/// the exact same 0–100 Reference-Benchmarked rubric.
pub fn calculate_quality_score_from_meta(
    file_path: &str,
    meta: &ExtractedFileMetadata,
    vmaf_score: Option<f64>,
    ebur128_loudness: Option<f64>,
) -> f64 {
    let height: i64 = if meta.resolution.eq_ignore_ascii_case("4K") {
        2160
    } else if meta.resolution.contains('x') {
        meta.resolution
            .split('x')
            .nth(1)
            .and_then(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<i64>().ok())
            .unwrap_or(0)
    } else {
        meta.resolution
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse::<i64>()
            .unwrap_or(0)
    };

    let color_space_lower = meta.color_space.to_lowercase();
    let color_transfer_lower = meta.color_transfer.to_lowercase();
    let color_primaries_lower = meta.color_primaries.to_lowercase();
    let v_codec_lower = meta.video_codec.to_lowercase();
    let profile_lower = meta.video_profile.to_lowercase();

    let is_hdr = color_space_lower.contains("bt2020")
        || color_transfer_lower.contains("smpte2084")
        || color_transfer_lower.contains("arib-std-b67")
        || color_primaries_lower.contains("bt2020")
        || v_codec_lower.contains("hdr");

    let bit_depth = if profile_lower.contains("main 10")
        || profile_lower.contains("high 10")
        || profile_lower.contains("main10")
        || v_codec_lower.contains("10bit")
        || is_hdr
    {
        10
    } else {
        8
    };

    let sr_hz = meta
        .audio_sample_rate
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse::<u32>()
        .unwrap_or(48000);

    let audio_track_count = meta
        .audio_tracks
        .as_deref()
        .map(|s| s.split(',').filter(|p| !p.trim().is_empty()).count())
        .unwrap_or(if meta.audio_codec != "none" && !meta.audio_codec.is_empty() { 1 } else { 0 });

    let subtitle_track_count = meta
        .embedded_subtitles
        .as_deref()
        .map(|s| s.split(',').filter(|p| !p.trim().is_empty()).count())
        .unwrap_or(0);

    let input = crate::media_engine::QualityScoreInput {
        file_path,
        height,
        duration_sec: meta.duration as f64,
        video_bitrate_bps: meta.video_bitrate,
        frame_rate: meta.frame_rate,
        video_codec: &meta.video_codec,
        video_profile: &meta.video_profile,
        bit_depth,
        is_hdr,
        has_audio: audio_track_count > 0 && meta.audio_codec != "none",
        audio_codec: &meta.audio_codec,
        audio_channels: meta.audio_channels.unwrap_or(2),
        audio_sample_rate_hz: sr_hz,
        audio_bitrate_bps: 0,
        audio_track_count,
        subtitle_track_count,
        visual_frame_score: vmaf_score,
        ebur128_loudness,
    };

    crate::media_engine::compute_quality_score_unified(&input).overall as f64
}

pub async fn deduplicate_database(pool: &SqlitePool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Running database de-duplication pass...");

    // 2. Query all media items that have multiple files
    let duplicate_items: Vec<String> = sqlx::query_scalar(
        "SELECT media_item_id FROM media_files GROUP BY media_item_id HAVING COUNT(*) > 1"
    )
    .fetch_all(pool)
    .await?;

    for item_id in duplicate_items {
        let files = sqlx::query(
            "SELECT id, quality_score FROM media_files WHERE media_item_id = $1 ORDER BY quality_score DESC"
        )
        .bind(&item_id)
        .fetch_all(pool)
        .await?;

        if files.len() > 1 {
            let best_file_id: String = files[0].get("id");
            let best_score: f64 = files[0].get("quality_score");

            info!("De-duplicating item_id {}: Keeping file {} (score {}), deleting others", item_id, best_file_id, best_score);

            sqlx::query("DELETE FROM media_files WHERE media_item_id = $1 AND id != $2")
                .bind(&item_id)
                .bind(&best_file_id)
                .execute(pool)
                .await?;
        }
    }

    Ok(())
}

pub async fn run_checksum_deduplication(pool: &SqlitePool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use sqlx::Row;
    info!("Running database checksum-based deduplication...");
    
    // Group files by checksum where count > 1
    let duplicates = sqlx::query(
        "SELECT checksum, COUNT(*) as cnt FROM media_files WHERE checksum IS NOT NULL AND checksum != '' GROUP BY checksum HAVING COUNT(*) > 1"
    )
    .fetch_all(pool)
    .await?;

    for dup in duplicates {
        let checksum: String = dup.get("checksum");
        // Get all files with this checksum, sorted by quality score descending
        let files = sqlx::query(
            "SELECT id, media_item_id, file_path, quality_score FROM media_files WHERE checksum = $1 ORDER BY quality_score DESC"
        )
        .bind(&checksum)
        .fetch_all(pool)
        .await?;

        if files.len() > 1 {
            let primary_item_id: String = files[0].get("media_item_id");
            let primary_file_id: String = files[0].get("id");

            for other in &files[1..] {
                let other_item_id: String = other.get("media_item_id");
                let other_file_id: String = other.get("id");

                if other_item_id != primary_item_id {
                    info!("Checksum Deduplication: Merging file {} (item {}) under primary item {}", other_file_id, other_item_id, primary_item_id);
                    // Merge them: update the file to point to the primary media_item
                    sqlx::query("UPDATE media_files SET media_item_id = $1 WHERE id = $2")
                        .bind(&primary_item_id)
                        .bind(&other_file_id)
                        .execute(pool)
                        .await?;

                    // Delete the other empty media item (if it has no other files left)
                    let remaining_files_count: i64 = sqlx::query_scalar(
                        "SELECT COUNT(*) FROM media_files WHERE media_item_id = $1"
                    )
                    .bind(&other_item_id)
                    .fetch_one(pool)
                    .await?;

                    if remaining_files_count == 0 {
                        info!("Checksum Deduplication: Migrating relations and deleting orphaned duplicate media item {}", other_item_id);
                        let mut tx = pool.begin().await?;
                        let _ = sqlx::query("UPDATE subtitles SET media_item_id = $1 WHERE media_item_id = $2")
                            .bind(&primary_item_id)
                            .bind(&other_item_id)
                            .execute(&mut *tx)
                            .await?;
                        let _ = sqlx::query("UPDATE schedule_entries SET media_item_id = $1 WHERE media_item_id = $2")
                            .bind(&primary_item_id)
                            .bind(&other_item_id)
                            .execute(&mut *tx)
                            .await?;
                        let _ = sqlx::query("UPDATE playback_history SET media_item_id = $1 WHERE media_item_id = $2")
                            .bind(&primary_item_id)
                            .bind(&other_item_id)
                            .execute(&mut *tx)
                            .await?;
                        let _ = sqlx::query("UPDATE watchlists SET media_item_id = $1 WHERE media_item_id = $2")
                            .bind(&primary_item_id)
                            .bind(&other_item_id)
                            .execute(&mut *tx)
                            .await?;
                        sqlx::query("DELETE FROM media_items WHERE id = $1")
                            .bind(&other_item_id)
                            .execute(&mut *tx)
                            .await?;
                        tx.commit().await?;
                    }
                } else {
                    // Files belong to the same item, keep only the best quality one
                    info!("Checksum Deduplication: Same item duplicate files. Keeping file {}, deleting other file {}", primary_file_id, other_file_id);
                    sqlx::query("DELETE FROM media_files WHERE id = $1")
                        .bind(&other_file_id)
                        .execute(pool)
                        .await?;
                }
            }
        }
    }
    Ok(())
}

async fn merge_duplicate_item_ids(pool: &SqlitePool, item_ids: Vec<String>) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    if item_ids.is_empty() {
        return Ok(String::new());
    }
    if item_ids.len() == 1 {
        return Ok(item_ids[0].clone());
    }

    // Find the best media item from the list (the one whose media file has the highest quality score)
    let mut best_item_id = item_ids[0].clone();
    let mut best_score = -1.0;

    for id in &item_ids {
        let score: f64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(quality_score), 0.0) FROM media_files WHERE media_item_id = $1"
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap_or(0.0);

        if score > best_score {
            best_score = score;
            best_item_id = id.clone();
        }
    }

    // Atomically migrate all foreign-key relations to best_item_id and delete duplicate records
    let mut tx = pool.begin().await?;
    for id in &item_ids {
        if id == &best_item_id {
            continue;
        }

        sqlx::query("UPDATE media_files SET media_item_id = $1 WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE subtitles SET media_item_id = $1 WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE schedule_entries SET media_item_id = $1 WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE playback_history SET media_item_id = $1 WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("UPDATE watchlists SET media_item_id = $1 WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("INSERT OR IGNORE INTO media_directors (media_item_id, director_id) SELECT $1, director_id FROM media_directors WHERE media_item_id = $2")
            .bind(&best_item_id)
            .bind(id)
            .execute(&mut *tx)
            .await?;

        sqlx::query("DELETE FROM media_directors WHERE media_item_id = $1").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM media_actors WHERE media_item_id = $1").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM media_items WHERE id = $1").bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;

    Ok(best_item_id)
}

pub async fn run_second_layer_deduplication(pool: &SqlitePool) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    info!("Running second-layer database de-duplication pass...");

    // 1. Group duplicate Movies ONLY by local poster_path (never merge Episodes/TVShows/Anime that share series artwork,
    //    and never merge on remote fallback poster URLs).
    let duplicate_posters: Vec<String> = sqlx::query_scalar(
        "SELECT poster_path FROM media_items \
         WHERE media_type = 'Movie' AND poster_path IS NOT NULL AND poster_path != '' \
         AND poster_path NOT LIKE 'http%' \
         GROUP BY poster_path HAVING COUNT(*) > 1"
    )
    .fetch_all(pool)
    .await?;

    for poster in duplicate_posters {
        let items = sqlx::query(
            "SELECT id FROM media_items WHERE media_type = 'Movie' AND poster_path = $1"
        )
        .bind(&poster)
        .fetch_all(pool)
        .await?;

        if items.len() > 1 {
            let item_ids: Vec<String> = items.iter().map(|r| r.get("id")).collect();
            let _ = merge_duplicate_item_ids(pool, item_ids).await?;
        }
    }

    // 2. Group duplicate Movies ONLY by synopsis (Episodes share parent series synopsis)
    let duplicate_synopses: Vec<String> = sqlx::query_scalar(
        "SELECT synopsis FROM media_items \
         WHERE media_type = 'Movie' AND synopsis IS NOT NULL AND synopsis != '' AND length(synopsis) > 50 \
         GROUP BY synopsis HAVING COUNT(*) > 1"
    )
    .fetch_all(pool)
    .await?;

    for synopsis in duplicate_synopses {
        let items = sqlx::query(
            "SELECT id FROM media_items WHERE media_type = 'Movie' AND synopsis = $1"
        )
        .bind(&synopsis)
        .fetch_all(pool)
        .await?;

        if items.len() > 1 {
            let item_ids: Vec<String> = items.iter().map(|r| r.get("id")).collect();
            let _ = merge_duplicate_item_ids(pool, item_ids).await?;
        }
    }

    // 3. Group duplicate Movies ONLY by imdb_id (Episodes share parent series imdb_id)
    let duplicate_imdb_ids: Vec<String> = sqlx::query_scalar(
        "SELECT imdb_id FROM media_items \
         WHERE media_type = 'Movie' AND imdb_id IS NOT NULL AND imdb_id != '' \
         GROUP BY imdb_id HAVING COUNT(*) > 1"
    )
    .fetch_all(pool)
    .await?;

    for imdb in duplicate_imdb_ids {
        let items = sqlx::query(
            "SELECT id FROM media_items WHERE media_type = 'Movie' AND imdb_id = $1"
        )
        .bind(&imdb)
        .fetch_all(pool)
        .await?;

        if items.len() > 1 {
            let item_ids: Vec<String> = items.iter().map(|r| r.get("id")).collect();
            let _ = merge_duplicate_item_ids(pool, item_ids).await?;
        }
    }

    // 4. Group duplicate Movies by title similarity within the same release year
    //    (pre-bucketed by year & pre-normalized once: ~50-100x faster than global O(N^2)!)
    type MovieYearEntry = (String, String, String, Vec<String>);
    let mut by_year: std::collections::HashMap<i32, Vec<MovieYearEntry>> =
        std::collections::HashMap::new();
    let rows = sqlx::query(
        "SELECT id, title, year FROM media_items WHERE media_type = 'Movie' AND year IS NOT NULL"
    )
    .fetch_all(pool)
    .await?;

    for r in rows {
        let id: String = r.get("id");
        let title: String = r.get("title");
        if let Some(year) = r.get::<Option<i32>, _>("year") {
            let clean = title.to_lowercase().replace(['\'', ':', '.'], "").replace('-', " ");
            let words: Vec<String> = clean.split_whitespace().map(|w| w.to_string()).collect();
            by_year.entry(year).or_default().push((id, title, clean, words));
        }
    }

    let mut merged_ids = std::collections::HashSet::new();

    for bucket in by_year.values() {
        if bucket.len() < 2 {
            continue;
        }
        for i in 0..bucket.len() {
            let (id_a, title_a, clean_a, words_a) = &bucket[i];
            if merged_ids.contains(id_a) {
                continue;
            }

            for (id_b, title_b, clean_b, words_b) in bucket.iter().skip(i + 1) {
                if merged_ids.contains(id_a) || merged_ids.contains(id_b) {
                    continue;
                }

                let min_words = words_a.len().min(words_b.len());
                let is_match = if clean_a == clean_b {
                    true
                } else if min_words >= 2 {
                    if words_a.len() > words_b.len() {
                        words_b.iter().all(|w| words_a.contains(w))
                    } else {
                        words_a.iter().all(|w| words_b.contains(w))
                    }
                } else {
                    false
                };

                if is_match {
                    info!("Title Similarity Deduplication: Merging {} and {}", title_a, title_b);
                    if let Ok(surviving_id) = merge_duplicate_item_ids(pool, vec![id_a.clone(), id_b.clone()]).await {
                        if surviving_id == *id_a {
                            merged_ids.insert(id_b.clone());
                        } else {
                            merged_ids.insert(id_a.clone());
                            break;
                        }
                    }
                }
            }
        }
    }

    // 5. Run standard deduplicate pass
    deduplicate_database(pool).await?;

    // 6. Run content checksum-based deduplicate pass
    run_checksum_deduplication(pool).await?;

    Ok(())
}

use tauri::Emitter;

/// Main library scanner service running in background
pub async fn scan_directory(
    app: &tauri::AppHandle,
    pool: &SqlitePool,
    dir_path: &str,
) -> Result<(usize, usize), Box<dyn std::error::Error + Send + Sync>> {
    let root = Path::new(dir_path);
    if !root.exists() || !root.is_dir() {
        return Err("Scan path does not exist or is not a directory".into());
    }

    info!("Starting scan of library directory: {}", dir_path);

    // Prune files and items that no longer exist on disk
    let db_files = sqlx::query("SELECT id, media_item_id, file_path FROM media_files")
        .fetch_all(pool)
        .await;

    if let Ok(rows) = db_files {
        for row in rows {
            use sqlx::Row;
            let id: String = row.get("id");
            let media_item_id: String = row.get("media_item_id");
            let file_path: String = row.get("file_path");

            let path = Path::new(&file_path);
            // Only prune files that belong to the directory currently being scanned
            // so temporarily disconnected external drives are not wiped.
            if !path.starts_with(root) {
                continue;
            }
            if !path.exists() {
                info!("File no longer exists on disk: {}. Removing from library database.", file_path);
                
                let _ = sqlx::query("DELETE FROM media_files WHERE id = $1")
                    .bind(&id)
                    .execute(pool)
                    .await;

                // Check if any other files are left for this media item
                let files_left: i32 = sqlx::query_scalar("SELECT COUNT(*) FROM media_files WHERE media_item_id = $1")
                    .bind(&media_item_id)
                    .fetch_one(pool)
                    .await
                    .unwrap_or(0);

                if files_left == 0 {
                    info!("No files remaining for media item: {}. Deleting item from library catalog.", media_item_id);
                    let _ = sqlx::query("DELETE FROM media_items WHERE id = $1").bind(&media_item_id).execute(pool).await;
                    let _ = sqlx::query("DELETE FROM media_genres WHERE media_item_id = $1").bind(&media_item_id).execute(pool).await;
                    let _ = sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1").bind(&media_item_id).execute(pool).await;
                    let _ = sqlx::query("DELETE FROM subtitles WHERE media_item_id = $1").bind(&media_item_id).execute(pool).await;
                }
            }
        }
    }

    let db_subs = sqlx::query("SELECT id, file_path FROM subtitles WHERE subtitle_type = 'external'")
        .fetch_all(pool)
        .await;

    if let Ok(sub_rows) = db_subs {
        for row in sub_rows {
            use sqlx::Row;
            let id: String = row.get("id");
            let file_path: String = row.get("file_path");

            let path = Path::new(&file_path);
            // Only prune files that belong to the directory currently being scanned
            // so temporarily disconnected external drives are not wiped.
            if !path.starts_with(root) {
                continue;
            }
            if !path.exists() {
                info!("External subtitle file no longer exists: {}. Removing from library database.", file_path);
                let _ = sqlx::query("DELETE FROM subtitles WHERE id = $1")
                    .bind(&id)
                    .execute(pool)
                    .await;
            }
        }
    }

    // Run de-duplication pass
    if let Err(e) = deduplicate_database(pool).await {
        warn!("Database de-duplication failed: {}", e);
    }

    // 1. Check offline_mode and API keys (OS Keychain with SQLite fallback)
    let offline_mode = sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = 'offline_mode'")
        .fetch_optional(pool)
        .await
        .unwrap_or(None)
        .unwrap_or_default()
        == "true";
    let api_key = if offline_mode { None } else { crate::secrets::get_secret(pool, "tmdb_api_key").await };
    let omdb_key = if offline_mode { None } else { crate::secrets::get_secret(pool, "omdb_api_key").await };

    // 2. Single-pass directory walk collecting both videos and subtitles keyed by parent directory (O(V + S))
    let video_extensions = ["mp4", "mkv", "avi", "mov", "webm"];
    let sub_extensions = ["srt", "ass", "vtt"];
    let root_owned = root.to_path_buf();
    let (video_paths, subs_by_dir) = tokio::task::spawn_blocking(move || {
        let mut all_paths = Vec::new();
        let combined_exts = ["mp4", "mkv", "avi", "mov", "webm", "srt", "ass", "vtt"];
        walk_dir(&root_owned, &combined_exts, &mut all_paths);
        let mut vids = Vec::new();
        let mut subs: std::collections::HashMap<PathBuf, Vec<PathBuf>> = std::collections::HashMap::new();
        for p in all_paths {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()) {
                if video_extensions.contains(&ext.as_str()) {
                    vids.push(p);
                } else if sub_extensions.contains(&ext.as_str()) {
                    if let Some(parent) = p.parent() {
                        subs.entry(parent.to_path_buf()).or_default().push(p);
                    }
                }
            }
        }
        (vids, subs)
    })
    .await
    .map_err(|e| format!("Directory walk task failed: {}", e))?;
    let total_files = video_paths.len();

    let mut scanned_count = 0;
    let mut duplicate_count = 0;
    let mut last_lib_emit = std::time::Instant::now();

    // Set settings
    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'true')")
        .execute(pool)
        .await;
    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_stop_requested', 'false')")
        .execute(pool)
        .await;

    // 4. Process video files
    for (index, path) in video_paths.into_iter().enumerate() {
        // Check if user requested to stop scan
        let stop_requested: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'scan_stop_requested'")
            .fetch_optional(pool)
            .await
            .unwrap_or(None);
        if let Some(val) = stop_requested {
            if val == "true" {
                info!("Scan stopped by user request.");
                break;
            }
        }
        // Emit progress before starting analysis
        let progress = if total_files > 0 {
            ((index as f64) / (total_files as f64) * 100.0) as i32
        } else {
            0
        };
        let _ = app.emit("scan-progress", progress);

        let file_path_str = path.to_string_lossy().to_string();
        
        // Compute checksum to check if file already scanned
        let checksum = compute_fast_checksum(&path);
        
        // Check if file_path already exists in media_files
        let file_exists: Option<String> = sqlx::query_scalar(
            "SELECT id FROM media_files WHERE file_path = $1"
        )
        .bind(&file_path_str)
        .fetch_optional(pool)
        .await?;

        if file_exists.is_some() {
            continue; // Already in DB
        }

        // Check if duplicate file (same checksum)
        let dup_file: Option<String> = sqlx::query_scalar(
            "SELECT file_path FROM media_files WHERE checksum = $1 LIMIT 1"
        )
        .bind(&checksum)
        .fetch_optional(pool)
        .await?;

        if let Some(dup_path) = dup_file {
            warn!("Duplicate file detected: {} matches {}", file_path_str, dup_path);
            duplicate_count += 1;
        }

        // Perform instant filename and filesystem scan
        let (title, year, media_type) = parse_filename(&path);
        let embedded_ext_id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(extract_embedded_external_id);
        let file_size = fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);

        // Determine if matching MediaItem already exists (same title, year, and media_type)
        let item_id: Option<String> = sqlx::query_scalar(
            "SELECT id FROM media_items WHERE title = $1 AND year IS $2 AND media_type = $3 LIMIT 1"
        )
        .bind(&title)
        .bind(year)
        .bind(&media_type)
        .fetch_optional(pool)
        .await?;

        let item_id_val = if let Some(existing_item_id) = item_id {
            existing_item_id
        } else {
            // Fetch metadata online unless Offline / Air-Gapped Mode is enabled
            let mut online = if offline_mode {
                OnlineMetadata {
                    synopsis: String::new(),
                    rating: 0.0,
                    poster_path: None,
                    backdrop_path: None,
                    directors: Vec::new(),
                    cast: Vec::new(),
                    genres: Vec::new(),
                    runtime: None,
                    rt_score: None,
                    imdb_score: None,
                    imdb_id: None,
                }
            } else {
                let lookup_query = embedded_ext_id
                    .as_deref()
                    .filter(|id| id.starts_with("tmdb:"))
                    .unwrap_or(&title);
                fetch_online_metadata(lookup_query, year, &media_type, api_key.clone(), omdb_key.clone()).await
            };

            // Local reference database fallback if TMDb did not return a poster
            if online.poster_path.is_none() && media_type == "Movie" {
                if let Ok(Some(ref_row)) = sqlx::query(
                    "SELECT synopsis, rating, poster_path, director, cast_actors FROM all_movies WHERE title = $1 LIMIT 1"
                )
                .bind(&title)
                .fetch_optional(pool)
                .await {
                    let synopsis: String = ref_row.get("synopsis");
                    let rating: f64 = ref_row.get("rating");
                    let poster_path: Option<String> = ref_row.get("poster_path");
                    let director: String = ref_row.get("director");
                    let cast_actors: String = ref_row.get("cast_actors");

                    online.synopsis = synopsis;
                    online.rating = rating;
                    online.poster_path = poster_path;
                    if !director.is_empty() {
                        online.directors = vec![director];
                    }
                    if !cast_actors.is_empty() {
                        online.cast = cast_actors.split(", ").map(|s| s.to_string()).collect();
                    }
                }
            }

            // Create a new MediaItem
            let new_item_id = format!("item_{}", uuid::Uuid::new_v4());
            let final_runtime = online.runtime.unwrap_or(0);
            
            // Download poster locally if online poster_path exists
            let local_poster_path = if let Some(ref path_str) = online.poster_path {
                download_poster_locally(app, path_str).await
            } else {
                None
            };

            let capitalized_inserted_title = capitalize_title(&title);
            sqlx::query(
                "INSERT INTO media_items (id, title, original_title, media_type, year, runtime, synopsis, rating, poster_path, backdrop_path, rt_score, imdb_score, imdb_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"
            )
            .bind(&new_item_id)
            .bind(&capitalized_inserted_title)
            .bind(&capitalized_inserted_title)
            .bind(&media_type)
            .bind(year)
            .bind(final_runtime)
            .bind(&online.synopsis)
            .bind(online.rating)
            .bind(local_poster_path.clone().or(online.poster_path.clone()))
            .bind(&online.backdrop_path)
            .bind(&online.rt_score)
            .bind(&online.imdb_score)
            .bind(&online.imdb_id)
            .execute(pool)
            .await?;

            // Populate genres
            for genre_name in &online.genres {
                let mut genre_id: Option<String> = sqlx::query_scalar("SELECT id FROM genres WHERE name = $1")
                    .bind(genre_name)
                    .fetch_optional(pool)
                    .await?;

                if genre_id.is_none() {
                    let new_id = format!("gen_{}", uuid::Uuid::new_v4());
                    sqlx::query("INSERT INTO genres (id, name) VALUES ($1, $2)")
                        .bind(&new_id)
                        .bind(genre_name)
                        .execute(pool)
                        .await?;
                    genre_id = Some(new_id);
                }

                sqlx::query("INSERT INTO media_genres (media_item_id, genre_id) VALUES ($1, $2)")
                    .bind(&new_item_id)
                    .bind(genre_id.unwrap())
                    .execute(pool)
                    .await?;
            }

            // Populate directors
            for dir_name in &online.directors {
                let mut dir_id: Option<String> = sqlx::query_scalar("SELECT id FROM directors WHERE name = $1")
                    .bind(dir_name)
                    .fetch_optional(pool)
                    .await?;

                if dir_id.is_none() {
                    let new_id = format!("dir_{}", uuid::Uuid::new_v4());
                    sqlx::query("INSERT INTO directors (id, name) VALUES ($1, $2)")
                        .bind(&new_id)
                        .bind(dir_name)
                        .execute(pool)
                        .await?;
                    dir_id = Some(new_id);
                }

                sqlx::query("INSERT INTO media_directors (media_item_id, director_id) VALUES ($1, $2)")
                    .bind(&new_item_id)
                    .bind(dir_id.unwrap())
                    .execute(pool)
                    .await?;
            }

            // Populate cast actors
            for act_name in &online.cast {
                let mut act_id: Option<String> = sqlx::query_scalar("SELECT id FROM actors WHERE name = $1")
                    .bind(act_name)
                    .fetch_optional(pool)
                    .await?;

                if act_id.is_none() {
                    let new_id = format!("act_{}", uuid::Uuid::new_v4());
                    sqlx::query("INSERT INTO actors (id, name) VALUES ($1, $2)")
                        .bind(&new_id)
                        .bind(act_name)
                        .execute(pool)
                        .await?;
                    act_id = Some(new_id);
                }

                sqlx::query("INSERT INTO media_actors (media_item_id, actor_id) VALUES ($1, $2)")
                    .bind(&new_item_id)
                    .bind(act_id.unwrap())
                    .execute(pool)
                    .await?;
            }

            // Populate Automated Tags: Documentary, TV show, Movie, Animation
            let mut auto_tags = Vec::new();
            if media_type == "Movie" {
                auto_tags.push("Movie".to_string());
            }
            if media_type == "Episode" || media_type == "TVShow" || media_type == "Anime" {
                auto_tags.push("TV show".to_string());
            }
            if media_type == "Documentary" || online.genres.iter().any(|g| g.to_lowercase().contains("documentary")) {
                auto_tags.push("Documentary".to_string());
            }
            if online.directors.iter().any(|d| d.to_lowercase().contains("walt disney")) || online.genres.iter().any(|g| g.to_lowercase().contains("animation")) {
                auto_tags.push("Animation".to_string());
            }

            for tag_name in &auto_tags {
                let mut tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
                    .bind(tag_name)
                    .fetch_optional(pool)
                    .await?;

                if tag_id.is_none() {
                    let new_id = format!("tag_{}", uuid::Uuid::new_v4());
                    sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                        .bind(&new_id)
                        .bind(tag_name)
                        .execute(pool)
                        .await?;
                    tag_id = Some(new_id);
                }

                sqlx::query("INSERT INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
                    .bind(&new_item_id)
                    .bind(tag_id.unwrap())
                    .execute(pool)
                    .await?;
            }

            new_item_id
        };

        // Create MediaFile entry with placeholders and quality_score_done = 0
        let file_id = format!("file_{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO media_files (id, media_item_id, file_path, file_size, checksum, video_codec, audio_codec, resolution, duration, video_bitrate, frame_rate, audio_channels, audio_language, quality_score, quality_score_done) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"
        )
        .bind(&file_id)
        .bind(&item_id_val)
        .bind(&file_path_str)
        .bind(file_size)
        .bind(&checksum)
        .bind("Unknown")
        .bind("Unknown")
        .bind("Unknown")
        .bind(0)
        .bind(Option::<i64>::None)
        .bind(Option::<f64>::None)
        .bind(Option::<i32>::None)
        .bind(Option::<String>::None)
        .bind(0.0)
        .bind(0) // 0 means pending evaluation!
        .execute(pool)
        .await?;

        scanned_count += 1;
        // Throttle `library-updated` emissions during large scans (at most once every 2s)
        if last_lib_emit.elapsed() >= std::time::Duration::from_secs(2) {
            last_lib_emit = std::time::Instant::now();
            let _ = app.emit("library-updated", ());
        }

        // Auto-associate subtitles via O(1) parent-directory bucket lookup
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if let Some(dir_subs) = path.parent().and_then(|p| subs_by_dir.get(p)) {
            for sub_path in dir_subs {
                let sub_stem = sub_path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if sub_stem.starts_with(stem) {
                    let sub_path_str = sub_path.to_string_lossy().to_string();
                    
                    let sub_exists: Option<String> = sqlx::query_scalar(
                        "SELECT id FROM subtitles WHERE file_path = $1"
                    )
                    .bind(&sub_path_str)
                    .fetch_optional(pool)
                    .await?;

                    if sub_exists.is_none() {
                        let sub_id = format!("sub_{}", uuid::Uuid::new_v4());
                        let language = if sub_stem.ends_with(".en") || name_lower_has_lang(sub_stem, "english") {
                            "en".to_string()
                        } else if sub_stem.ends_with(".fr") || name_lower_has_lang(sub_stem, "french") {
                            "fr".to_string()
                        } else {
                            "en".to_string()
                        };

                        sqlx::query(
                            "INSERT INTO subtitles (id, media_item_id, language, subtitle_type, file_path, is_default) \
                             VALUES ($1, $2, $3, $4, $5, $6)"
                        )
                        .bind(&sub_id)
                        .bind(&item_id_val)
                        .bind(&language)
                        .bind("external")
                        .bind(&sub_path_str)
                        .bind(1)
                        .execute(pool)
                        .await?;
                    }
                }
            }
        }
    }

    let _ = sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES ('scan_in_progress', 'false')")
        .execute(pool)
        .await;
    let _ = app.emit("scan-progress", 100);
    info!("Completed directory scan. Imported {} new files. Found {} duplicates.", scanned_count, duplicate_count);
    Ok((scanned_count, duplicate_count))
}

fn name_lower_has_lang(name: &str, lang: &str) -> bool {
    name.to_lowercase().contains(lang)
}

pub async fn check_and_clean_tags(pool: &sqlx::SqlitePool, media_item_id: &str) -> Result<(), sqlx::Error> {
    // 1. Get the duration from the file(s) associated with this media item
    let duration: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(duration), 0) FROM media_files WHERE media_item_id = $1"
    )
    .bind(media_item_id)
    .fetch_one(pool)
    .await
    .unwrap_or(0);

    // 2. Fetch all current tags for this media item
    let current_tags: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM tags WHERE id IN (SELECT tag_id FROM media_tags WHERE media_item_id = $1)"
    )
    .bind(media_item_id)
    .fetch_all(pool)
    .await
    .unwrap_or_default();

    let mut tags_to_add = Vec::new();
    let mut tags_to_remove = Vec::new();

    // Rule: Add "Shorts" if duration is between 1 second and 30 minutes (1800 seconds)
    if duration > 0 && duration < 1800
        && !current_tags.contains(&"Shorts".to_string()) {
            tags_to_add.push("Shorts".to_string());
        }

    // Rule: If shorter than 30 minutes (1800s) (is a "Short"), it CANNOT be a "Movie". Always remove the "Movie" tag.
    if duration > 0 && duration < 1800
        && current_tags.contains(&"Movie".to_string()) {
            tags_to_remove.push("Movie".to_string());
        }

    // Apply removals
    for tag_name in &tags_to_remove {
        let tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
            .bind(tag_name)
            .fetch_optional(pool)
            .await?;
        if let Some(tid) = tag_id {
            sqlx::query("DELETE FROM media_tags WHERE media_item_id = $1 AND tag_id = $2")
                .bind(media_item_id)
                .bind(tid)
                .execute(pool)
                .await?;
        }
    }

    // Apply additions
    for tag_name in &tags_to_add {
        let mut tag_id: Option<String> = sqlx::query_scalar("SELECT id FROM tags WHERE name = $1")
            .bind(tag_name)
            .fetch_optional(pool)
            .await?;

        if tag_id.is_none() {
            let new_id = format!("tag_{}", uuid::Uuid::new_v4());
            sqlx::query("INSERT INTO tags (id, name) VALUES ($1, $2)")
                .bind(&new_id)
                .bind(tag_name)
                .execute(pool)
                .await?;
            tag_id = Some(new_id);
        }

        sqlx::query("INSERT OR IGNORE INTO media_tags (media_item_id, tag_id) VALUES ($1, $2)")
            .bind(media_item_id)
            .bind(tag_id.unwrap())
            .execute(pool)
            .await?;
    }

    Ok(())
}

#[cfg(test)]
mod scanner_tests {
    use super::*;

    #[test]
    fn parse_filename_distinguishes_episodes_from_movies() {
        let (title, year, mt) = parse_filename(Path::new("/tv/Severance.S01E02.Half.Loop.1080p.mkv"));
        assert_eq!(mt, "Episode");
        assert!(title.contains("S01E02"));
        assert_eq!(year, None);

        // Movie containing "DTS1" or "S1080p" must NOT be misclassified as Episode
        let (m_title, m_year, m_mt) = parse_filename(Path::new("/movies/Interstellar.2014.DTS1.1080p.mkv"));
        assert_eq!(m_mt, "Movie");
        assert_eq!(m_year, Some(2014));
        assert_eq!(m_title, "Interstellar");
    }

    #[test]
    fn sha256_multi_offset_checksum_distinguishes_files_with_same_prefix() {
        let base = std::env::temp_dir().join(format!("szklana_sha_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let f1 = base.join("a.bin");
        let f2 = base.join("b.bin");

        let mut data1 = vec![0xAAu8; 3 * 1024 * 1024];
        let mut data2 = vec![0xAAu8; 3 * 1024 * 1024];
        data2[2 * 1024 * 1024 + 500] = 0xBB; // Differs only in tail chunk

        std::fs::write(&f1, &data1).unwrap();
        std::fs::write(&f2, &data2).unwrap();

        let h1 = calculate_real_checksum(&f1).unwrap();
        let h2 = calculate_real_checksum(&f2).unwrap();
        assert_eq!(h1.len(), 64); // SHA-256 hex length
        assert_ne!(h1, h2);

        data1.clear();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn urlencode_encodes_utf8_bytes_correctly() {
        assert_eq!(urlencode("Été 2026"), "%C3%89t%C3%A9%202026");
    }

    #[test]
    fn clean_filename_handles_glued_year_and_release_tags() {
        let (title, year) = clean_filename("Charlie Chaplin City Lights1931 Brrip   Yify");
        assert_eq!(title, "Charlie Chaplin City Lights");
        assert_eq!(year, Some(1931));
    }

    #[test]
    fn parse_filename_covers_all_15_complex_edge_cases() {
        // 1. Years inside movie titles & identical title/year
        assert_eq!(
            parse_filename(Path::new("/movies/Blade.Runner.2049.2017.1080p.mkv")),
            ("Blade Runner 2049".to_string(), Some(2017), "Movie".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/movies/2046.2004.BluRay.mkv")),
            ("2046".to_string(), Some(2004), "Movie".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/movies/1984 (1984).mkv")),
            ("1984".to_string(), Some(1984), "Movie".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/movies/1917.mkv")),
            ("1917".to_string(), None, "Movie".to_string())
        );

        // 2. Leading bracketed year & Criterion tag
        assert_eq!(
            parse_filename(Path::new("/movies/[1997] Perfect Blue [Criterion].mkv")),
            ("Perfect Blue".to_string(), Some(1997), "Movie".to_string())
        );

        // 3. Embedded Plex/Jellyfin/Radarr IDs
        assert_eq!(
            parse_filename(Path::new("/movies/City Lights (1931) {tmdb-901}.mkv")),
            ("City Lights".to_string(), Some(1931), "Movie".to_string())
        );
        assert_eq!(
            extract_embedded_external_id("City Lights (1931) {tmdb-901}"),
            Some("tmdb:901".to_string())
        );
        assert_eq!(
            extract_embedded_external_id("Twin Peaks [imdb-tt0098936]"),
            Some("tt0098936".to_string())
        );

        // 4 & 5. Website watermarks + French/streaming/Atmos/release-group cut
        assert_eq!(
            parse_filename(Path::new("/movies/www.Cpasbien.pw - Le.Parrain.TRUEFRENCH.1080p.NF.WEB-DL.Atmos-FLUX.mkv")),
            ("Le Parrain".to_string(), None, "Movie".to_string())
        );

        // 7. Disc-split movies
        assert_eq!(
            parse_filename(Path::new("/movies/Satantango.1994.CD1.1080p.mkv")),
            ("Satantango".to_string(), Some(1994), "Movie".to_string())
        );

        // 8, 9, 10. TV 1x01, multi-episode, mixed-case tags, and year inside show name
        assert_eq!(
            parse_filename(Path::new("/tv/Twin.Peaks.1x01.Pilot.BluRay.Hevc.mkv")),
            ("Twin Peaks - S01E01 - Pilot".to_string(), None, "Episode".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/tv/Twin.Peaks.(1990).S01E01E02.1080p.mkv")),
            ("Twin Peaks - S01E01-E02".to_string(), None, "Episode".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/tv/The.Vietnam.War.Part.01.1080p.mkv")),
            ("The Vietnam War - S01E01".to_string(), None, "Episode".to_string())
        );

        // 6 & 11. Anime fansub brackets, CRC32 & absolute numbering
        assert_eq!(
            parse_filename(Path::new("/anime/[SubsPlease] Cowboy Bebop - 01 (1080p) [A1B2C3D4].mkv")),
            ("Cowboy Bebop - S01E01".to_string(), None, "Episode".to_string())
        );

        // 12 & 13. macOS NFD decomposed accents, apostrophes & Roman numerals
        assert_eq!(capitalize_title("Ame\u{0301}lie"), "Ame\u{0301}lie");
        assert_eq!(capitalize_title("schindler's list"), "Schindler's List");
        assert_eq!(capitalize_title("don't look up"), "Don't Look Up");
        assert_eq!(capitalize_title("the godfather part ii"), "The Godfather Part II");
        assert_eq!(capitalize_title("rocky iii"), "Rocky III");

        // 14. Generic filename & Season-folder parent fallback
        assert_eq!(
            parse_filename(Path::new("/Movies/City Lights (1931)/movie.mkv")),
            ("City Lights".to_string(), Some(1931), "Movie".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/TV/Twin Peaks/Season 1/S01E01.mkv")),
            ("Twin Peaks - S01E01".to_string(), None, "Episode".to_string())
        );

        // 15. False-positive Trailer vs TV Show & Documentary folder inheritance
        assert_eq!(
            parse_filename(Path::new("/tv/Trailer.Park.Boys.S01E01.mkv")),
            ("Trailer Park Boys - S01E01".to_string(), None, "Episode".to_string())
        );
        assert_eq!(
            parse_filename(Path::new("/Documentaries/Grizzly Man (2005).mkv")),
            ("Grizzly Man".to_string(), Some(2005), "Documentary".to_string())
        );
    }

    #[test]
    fn candidate_scorer_prefers_exact_title_and_year_match() {
        let exact = serde_json::json!({
            "title": "City Lights",
            "release_date": "1931-02-01",
            "poster_path": "/abc.jpg",
            "vote_count": 2000
        });
        let wrong_remake = serde_json::json!({
            "title": "City Lights Documentary",
            "release_date": "2019-05-01",
            "poster_path": "/xyz.jpg",
            "vote_count": 50
        });
        assert!(score_tmdb_candidate(&exact, "City Lights", Some(1931)) > score_tmdb_candidate(&wrong_remake, "City Lights", Some(1931)));
    }

    #[test]
    fn custom_rest_url_guard_and_json_path_work() {
        assert!(validate_custom_rest_url("https://api.tvmaze.com/search/shows?q=twin").is_ok());
        assert!(validate_custom_rest_url("http://api.tvmaze.com/search").is_err());
        assert!(validate_custom_rest_url("https://127.0.0.1:8098/api").is_err());
        assert!(validate_custom_rest_url("https://192.168.1.5/api").is_err());
        assert!(validate_custom_rest_url("https://localhost/api").is_err());

        let sample = serde_json::json!({ "data": [{ "show": { "name": "Twin Peaks" } }] });
        assert_eq!(extract_json_path(&sample, "data.0.show.name").and_then(|v| v.as_str()), Some("Twin Peaks"));
    }

    #[cfg(unix)]
    #[test]
    fn walk_dir_skips_circular_symlinks_without_stack_overflow() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("szklana_symlink_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).unwrap();
        let movie = base.join("sample.mkv");
        std::fs::write(&movie, b"mkv").unwrap();
        let loop_link = base.join("loop");
        symlink(&base, &loop_link).unwrap();

        let mut found = Vec::new();
        walk_dir(&base, &["mkv"], &mut found);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0], movie);

        let _ = std::fs::remove_dir_all(&base);
    }
}
