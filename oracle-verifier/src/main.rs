//! 실행 파일: 웹 UI 서버 + CI용 명령줄.
//!
//! ```text
//! oracle-verifier                 웹 UI (http://localhost:8080, PORT로 변경)
//! oracle-verifier check           모든 층을 돌려 요약을 찍고, 원본이 하나라도 증명이 아니면 종료 코드 1
//! oracle-verifier report [파일]    Markdown 감사 보고서를 쓴다 (기본 report.md), 종료 코드는 check와 같음
//! ```
//!
//! 판정은 모두 Rust에서 하고, 브라우저는 결과 JSON을 그리기만 한다.

use std::process::ExitCode;

use oracle_verifier::layers::{curve, exp_fixed, feeds, median, merkle, merkle_spec, sorting};
use oracle_verifier::{overview, report};
use serde_json::{Value, json};
use tiny_http::{Header, Method, Request, Response, Server};

/// UI는 실행 파일 안에 넣어 둔다. 파일 하나만 있으면 어디서든 돈다.
const INDEX_HTML: &str = include_str!("../static/index.html");

fn main() -> ExitCode {
    sorting::quiet_panics();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("report") => {
            let path = args.get(1).cloned().unwrap_or_else(|| "report.md".into());
            let (md, gate) = report::markdown(&report::today());
            if let Err(e) = std::fs::write(&path, md) {
                eprintln!("보고서를 쓸 수 없음: {e}");
                return ExitCode::from(2);
            }
            println!("보고서: {path}");
            exit(&gate)
        }
        Some("serve") | None => {
            serve();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("모르는 명령: {other}\n사용법: oracle-verifier [serve | check | report [파일]]");
            ExitCode::from(2)
        }
    }
}

/// CI용: 표를 찍고 관문 결과로 종료 코드를 정한다.
fn check() -> ExitCode {
    let map = overview::build();
    println!("{:<26} {:<6} {:>8} {:>8} {:>10} {:>8}", "층", "원본", "검증기", "기준선", "경우", "ms");
    for r in &map {
        let mk = |k: usize| if r.mutants > 0 { format!("{k}/{}", r.mutants) } else { "-".into() };
        println!(
            "{:<26} {:<6} {:>8} {:>8} {:>10} {:>8}",
            r.layer, r.original, mk(r.verifier_kills), mk(r.baseline_kills), r.cases, r.elapsed_ms
        );
    }
    exit(&report::gate(&map))
}

fn exit(g: &report::Gate) -> ExitCode {
    if g.passed {
        println!("관문 통과");
        ExitCode::SUCCESS
    } else {
        for f in &g.failures {
            eprintln!("관문 실패: {f}");
        }
        ExitCode::from(1)
    }
}

fn serve() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let server = Server::http(format!("0.0.0.0:{port}")).expect("서버를 열 수 없음 (포트가 이미 쓰이는지 확인)");
    println!("블록체인 오라클 검증기: http://localhost:{port}");
    for req in server.incoming_requests() {
        // 판정은 CPU를 쓰므로 요청마다 스레드 하나
        std::thread::spawn(move || handle(req));
    }
}

/// "a=1&b=2" 에서 key의 값을 꺼낸다.
fn query<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    url.split_once('?')?.1.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then_some(v)
    })
}

fn num<T: std::str::FromStr>(url: &str, key: &str, default: T) -> T {
    query(url, key).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// 판정 결과에 걸린 시간을 붙인다 (효율성 보고용)
fn timed<F: FnOnce() -> Value>(f: F) -> Value {
    let t = std::time::Instant::now();
    let mut v = f();
    v["elapsed_ms"] = json!(t.elapsed().as_millis());
    v
}

fn handle(mut req: Request) {
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let html = |s: String, ctype: &str| {
        Response::from_string(s).with_header(Header::from_bytes("Content-Type", ctype).unwrap())
    };

    let result: Result<Value, String> = match (req.method(), path.as_str()) {
        (Method::Get, "/") => {
            let _ = req.respond(html(INDEX_HTML.into(), "text/html; charset=utf-8"));
            return;
        }
        // 감사 보고서 내려받기
        (Method::Get, "/api/report.md") => {
            let (md, _) = report::markdown(&report::today());
            let resp = html(md, "text/markdown; charset=utf-8").with_header(
                Header::from_bytes("Content-Disposition", "attachment; filename=\"oracle-report.md\"").unwrap(),
            );
            let _ = req.respond(resp);
            return;
        }
        // 명세 지도: 모든 층을 기본 설정으로
        (Method::Get, "/api/overview") => Ok(timed(|| {
            let map = overview::build();
            let g = report::gate(&map);
            json!({ "map": map, "gate": { "passed": g.passed, "failures": g.failures } })
        })),
        // 계산 층: scale = 10의 지수 (4면 전수, 18이면 표본), tol = 허용 ulp
        (Method::Get, "/api/exp") => {
            let scale = num(&url, "scale", 18u32).clamp(2, 18);
            let tol = num(&url, "tol", 32u128);
            Ok(timed(|| {
                let (v, b) = exp_fixed::run(scale, tol);
                json!({ "verifier": v, "baseline": b })
            }))
        }
        (Method::Get, "/api/median") => Ok(timed(|| {
            let (v, b) = median::run(num(&url, "max_n", 5usize));
            json!({ "verifier": v, "baseline": b })
        })),
        // 정렬: 강한 명세를 검증기 열로, 약한 명세를 추가 열로
        (Method::Get, "/api/sort") => Ok(timed(|| {
            let (w, s, b) = sorting::run(num(&url, "max_n", 5usize));
            json!({ "verifier": s, "baseline": b, "weak": w })
        })),
        // 머클: 구현 판정 + 명세 자체 판정
        (Method::Get, "/api/merkle") => Ok(timed(|| {
            let (v, b) = merkle::run(num(&url, "max", 40usize));
            json!({ "verifier": v, "baseline": b, "specs": merkle_spec::run(num(&url, "spec_len", 6usize)) })
        })),
        (Method::Get, "/api/curve") => Ok(timed(|| {
            let (v, b, l) = curve::run();
            json!({ "verifier": v, "baseline": b, "layers": l, "layer_names": curve::LAYERS, "p": curve::P })
        })),
        (Method::Get, "/api/feeds/preset") => {
            Ok(json!({ "text": feeds::preset(query(&url, "name").unwrap_or("honest")) }))
        }
        (Method::Post, "/api/feeds") => {
            let mut body = String::new();
            let _ = req.as_reader().read_to_string(&mut body);
            let tol = num(&url, "tol", 10u64);
            feeds::parse_feeds(&body).map(|fs| {
                let report = feeds::analyze(&fs, tol);
                json!({ "feeds": fs, "report": report })
            })
        }
        _ => Err(format!("없는 경로: {path}")),
    };

    let (status, body) = match result {
        Ok(v) => (200, v.to_string()),
        Err(e) => (400, json!({ "error": e }).to_string()),
    };
    let _ = req.respond(html(body, "application/json; charset=utf-8").with_status_code(status));
}
