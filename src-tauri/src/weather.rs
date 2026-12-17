use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Debug)]
pub struct WeatherInfo {
    pub temp_c: i32,
    pub condition: String,
    pub icon_kind: String, // "sun", "moon", "cloud", "rain", "storm", "snow", "fog"
    pub city: String,
    pub is_day: bool,
}

#[derive(Deserialize)]
struct IpWhoResp {
    success: Option<bool>,
    city: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

#[derive(Deserialize)]
struct GeoSearchResp {
    results: Option<Vec<GeoItem>>,
}

#[derive(Deserialize)]
struct GeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct OpenMeteoResp {
    current: OpenMeteoCurrent,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f64,
    weather_code: i32,
    is_day: i32,
}

pub async fn fetch_weather(city_override: Option<String>) -> Result<WeatherInfo, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .user_agent("StepAside/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    let (lat, lon, city) = if let Some(q) = city_override.filter(|s| !s.trim().is_empty()) {
        let url = format!(
            "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
            urlencoding_simple(q.trim())
        );
        let geo: GeoSearchResp = client
            .get(&url)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        let first = geo
            .results
            .and_then(|mut v| v.pop())
            .ok_or_else(|| "City not found".to_string())?;
        (first.latitude, first.longitude, first.name)
    } else {
        let resp: IpWhoResp = client
            .get("https://ipwho.is/")
            .send()
            .await
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if resp.success == Some(false) {
            return Err("Geolocation unavailable".into());
        }
        (
            resp.latitude.ok_or("Missing lat")?,
            resp.longitude.ok_or("Missing lon")?,
            resp.city.unwrap_or_else(|| "Local".into()),
        )
    };

    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code,is_day&timezone=auto",
        lat, lon
    );
    let data: OpenMeteoResp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let is_day = data.current.is_day == 1;
    let (condition, icon_kind) = map_wmo_code(data.current.weather_code, is_day);

    Ok(WeatherInfo {
        temp_c: data.current.temperature_2m.round() as i32,
        condition: condition.to_string(),
        icon_kind: icon_kind.to_string(),
        city,
        is_day,
    })
}

fn map_wmo_code(code: i32, is_day: bool) -> (&'static str, &'static str) {
    match code {
        0 => ("Clear", if is_day { "sun" } else { "moon" }),
        1 | 2 => ("Partly Cloudy", if is_day { "sun" } else { "moon" }),
        3 => ("Overcast", "cloud"),
        45 | 48 => ("Foggy", "fog"),
        51..=67 | 80..=82 => ("Rain", "rain"),
        71..=77 | 85..=86 => ("Snow", "snow"),
        95..=99 => ("Thunderstorm", "storm"),
        _ => ("Clear", if is_day { "sun" } else { "moon" }),
    }
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
