//! Runs the readers against the real buckets with `curl` as the transport, counting requests and bytes.
use sl_metoffice::catalog::{Newest, list_base};
use sl_metoffice::ensemble::{self, Access, Field, PRECIPITATION_1H};
use sl_metoffice::grid::{Cell, LatLon, model_cell};
use sl_metoffice::http::{Body, Fetch, Origin, Range};
use sl_metoffice::param::{Product, spec};
use sl_metoffice::series::{HEADER_LEN, Header};
use sl_metoffice::site::SiteId;
use sl_metoffice::time::{HOUR, UnixTime};
use sl_metoffice::{Error, ingest, landobs, radar};
use std::cell::Cell as Count;
use std::process::Command;

#[derive(Default)]
struct Curl {
    requests: Count<usize>,
    bytes: Count<usize>,
}

/// Appends a response to a recording that `tests/recorded.rs` can replay.
fn record(
    dir: &std::path::Path,
    url: &str,
    range: Option<String>,
    status: u16,
    content_range: &str,
    bytes: &[u8],
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let index = dir.join("index.jsonl");
    let n = std::fs::read_to_string(&index).map_or(0, |s| s.lines().count());
    let file = format!("{n:03}.bin");
    std::fs::write(dir.join(&file), bytes)?;
    #[expect(clippy::disallowed_methods, reason = "a command-line tool, never built for wasm")]
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let line = serde_json::json!({"url": url, "range": range, "status": status, "content_range": content_range, "file": file, "retrieved": UnixTime(now).stamp()});
    std::fs::write(&index, std::fs::read_to_string(&index).unwrap_or_default() + &line.to_string() + "\n")
}

impl Curl {
    fn take(&self) -> (usize, usize) {
        (self.requests.take(), self.bytes.take())
    }
}

impl Fetch for Curl {
    async fn get(&self, url: &str, range: Option<Range>) -> sl_metoffice::Result<Body> {
        let range_header = range.map(|r| r.header());
        let file = std::env::temp_dir().join(format!("sl-live-{}", std::process::id()));
        let mut cmd = Command::new("curl");
        cmd.args(["-sS", "--max-time", "60", "-w", "%{http_code}\n%header{content-range}", "-o"]).arg(&file);
        if let Some(r) = range {
            cmd.arg("-H").arg(format!("Range: {}", r.header()));
        }
        let out = cmd.arg(url).output().map_err(|e| Error::Transport(e.to_string()))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let (status, content_range) = text
            .split_once('\n')
            .ok_or_else(|| Error::Transport(String::from_utf8_lossy(&out.stderr).into_owned()))?;
        let status = status.parse().unwrap_or(0);
        let bytes = std::fs::read(&file).unwrap_or_default();
        self.requests.set(self.requests.get() + 1);
        self.bytes.set(self.bytes.get() + bytes.len());
        if let Some(dir) = std::env::var_os("SL_RECORD") {
            record(dir.as_ref(), url, range_header, status, content_range, &bytes)
                .map_err(|e| Error::Transport(e.to_string()))?;
        }
        if !(200..300).contains(&status) {
            return Err(Error::Http { status, url: url.to_owned() });
        }
        Ok(Body { bytes, placed: Body::parse_content_range(content_range) })
    }
}

type Any<T = ()> = Result<T, Box<dyn std::error::Error>>;

async fn run(args: &[String]) -> Any {
    let curl = Curl::default();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        // blended <product> <param> <from> <to> <site,site> <base> [base...]
        ["blended", product, param, from, to, sites, bases @ ..] => {
            let product =
                if *product == "percentiles" { Product::Percentiles } else { Product::Probabilities };
            let origin = Origin::bucket(&product.bucket());
            let mut newest = Newest::default();
            for base in bases {
                newest.extend(list_base(&curl, &origin, product, UnixTime::parse(base)?).await?);
            }
            eprintln!("listing: {:?}", curl.take());
            let keys = newest.hourly(product, param, UnixTime::parse(from)?, UnixTime::parse(to)?);
            let spec = spec(product, param).ok_or("no spec")?;
            let got = ingest::ingest(&curl, &origin, &spec, &keys, 6).await?;
            eprintln!(
                "files {} failed {:?} clamped {} object {} bytes, download {:?}",
                keys.len(),
                got.failed,
                got.clamped,
                got.object.len(),
                curl.take()
            );
            let header = Header::parse(got.object.get(..HEADER_LEN).ok_or("header")?)?;
            let rows = got.sites.rows();
            for id in sites.split(',') {
                let id = SiteId::parse(id)?;
                let range = rows.get(&id).and_then(|r| header.row_range(*r)).ok_or("no such site")?;
                let steps = header.read_row(got.object.get(range).ok_or("row")?, id)?;
                println!(
                    "{}",
                    serde_json::json!({"site": id.to_string(), "levels": header.spec.levels, "valid": steps.iter().map(|s| s.valid.stamp()).collect::<Vec<_>>(),
                    "values": steps.iter().map(|s| s.values.clone()).collect::<Vec<_>>()})
                );
            }
        }
        // members <run> <first lead> <last lead> <col,row;...> temperature|rain whole|ranged <radius>
        ["members", run, first, last, cells, what, access, radius] => {
            let origin = Origin::bucket(ensemble::BUCKET);
            let field = if *what == "rain" {
                PRECIPITATION_1H
            } else {
                Field { file: "temperature_at_screen_level", variable: "air_temperature", units: "K" }
            };
            let access = if *access == "whole" { Access::Whole } else { Access::Ranged };
            let run = UnixTime::parse(run)?;
            for lead in first.parse::<i64>()?..=last.parse()? {
                let key = ensemble::key(run, run.plus(lead * HOUR), &field)?;
                for cell in cells.split(';') {
                    let (c, r) = cell.split_once(',').ok_or("cell")?;
                    let cell = Cell { col: c.parse()?, row: r.parse()? };
                    let w =
                        ensemble::fetch_window(&curl, &origin, &key, &field, cell, radius.parse()?, access)
                            .await?;
                    let w = w.ok_or("no such file")?;
                    let (requests, bytes) = curl.take();
                    println!(
                        "{}",
                        serde_json::json!({"lead": lead, "cell": [cell.col, cell.row], "centre": w.centre(), "ids": w.realizations,
                        "wet": w.count_at_least(0.0002), "requests": requests, "bytes": bytes})
                    );
                }
            }
        }
        // point <lat> <lon> <hour>: station list, station hour and radar for a place
        ["obs", station, hour] => {
            let origin = Origin::bucket(landobs::BUCKET);
            let hour = UnixTime::parse(hour)?;
            let drops = landobs::drops_for_hour(&curl, &origin, hour).await?;
            println!(
                "drops {:?} {:?}",
                drops.iter().map(landobs::Drop::prefix).collect::<Vec<_>>(),
                curl.take()
            );
            let mut merged: Option<landobs::StationFile> = None;
            for d in &drops {
                for key in landobs::files(&curl, &origin, d, Some(station)).await? {
                    let body = curl.get(&origin.url(&key), None).await?;
                    let f = landobs::StationFile::parse(std::str::from_utf8(&body.bytes)?)?;
                    match &mut merged {
                        Some(m) => m.merge(f)?,
                        None => merged = Some(f),
                    }
                }
            }
            let m = merged.ok_or("station not found")?;
            println!("{} {:?} requests {:?}\n{:#?}", m.name, m.place, curl.take(), m.hour(hour));
        }
        ["list", base] => {
            let origin = Origin::bucket(&Product::Percentiles.bucket());
            println!(
                "{} keys",
                list_base(&curl, &origin, Product::Percentiles, UnixTime::parse(base)?).await?.len()
            );
        }
        ["radar", lat, lon, time] => {
            let origin = Origin::bucket(radar::BUCKET);
            let place = LatLon { lat: lat.parse()?, lon: lon.parse()? };
            let body = curl.get(&origin.url(&radar::key(UnixTime::parse(time)?)), None).await?;
            let f = radar::read(&body.bytes, place, 2)?;
            println!(
                "{} rate {:?} mm/h, window {:?} {:?}; model cell {:?}",
                f.time.stamp(),
                f.rate(),
                f.rates(),
                curl.take(),
                model_cell(place)
            );
        }
        _ => return Err("usage: live blended|members|obs|radar ...".into()),
    }
    Ok(())
}

fn main() -> Any {
    let args: Vec<String> = std::env::args().skip(1).collect();
    pollster::block_on(run(&args))
}
