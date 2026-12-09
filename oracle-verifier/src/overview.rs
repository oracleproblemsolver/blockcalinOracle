//! 명세 지도: 모든 층을 기본 설정으로 돌리고, 칼럼의 주장 하나에 대어 한 화면에 모은다.
//!
//! 칼럼 7장의 결론:
//!   "경계는 분야를 따라가 아니라 명세가 어떤 언어로 쓰이는가를 따라 그어진다.
//!    대수 명세를 가진 오라클 문제는 분야와 상관없이 닫히고(같음 술어가 있으면 층마다),
//!    순서·극한·반올림 명세는 부등식 장치가 실행마다 맡고,
//!    명세가 없는 문제는 비교할 식이 없으므로 어떤 오라클로도 닫히지 않는다."
//!
//! 이 지도는 그 문장을 실제 실행 결과로 채운다. 층마다
//! 명세의 언어 → 닫히는 방식 → 정답 판정 → 검증기/기준선이 잡은 변이체 → 특이 결과.

use serde::Serialize;

use crate::layers::{curve, exp_fixed, feeds, median, merkle, merkle_spec, sorting};
use crate::verdict::Row;

#[derive(Debug, Clone, Serialize)]
pub struct MapRow {
    /// 층 이름
    pub layer: String,
    /// 칼럼의 어느 개념에서 왔나
    pub column_idea: String,
    /// 명세의 언어 (대수 / 부등식 / 순서 / 관측 일관성 / 명세 자체)
    pub spec_language: String,
    /// 어떻게 닫히나
    pub closure: String,
    /// 정답 구현의 판정 (없으면 "—")
    pub original: String,
    pub mutants: usize,
    pub verifier_kills: usize,
    pub baseline_kills: usize,
    /// 이 층에서만 보이는 결과 한 줄
    pub finding: String,
    /// 이 층의 검증기가 검사한 경우의 수 합 (모든 구현)
    pub cases: u64,
    /// 이 층을 판정하는 데 걸린 시간 (밀리초)
    pub elapsed_ms: u128,
}

fn count(rows: &[Row]) -> (String, usize, usize) {
    let orig = rows.iter().find(|r| !r.is_mutant).map(|r| r.label.clone()).unwrap_or("—".into());
    let mutants = rows.iter().filter(|r| r.is_mutant).count();
    let kills = rows.iter().filter(|r| r.is_mutant && r.verdict.refuted).count();
    (orig, mutants, kills)
}

fn cases(rows: &[Row]) -> u64 {
    rows.iter().map(|r| r.verdict.cases_checked).sum()
}

fn kills(rows: &[Row]) -> usize {
    rows.iter().filter(|r| r.is_mutant && r.verdict.refuted).count()
}

/// 기준선이 놓치고 검증기가 잡은 변이체 이름들
fn missed(ver: &[Row], base: &[Row]) -> Vec<String> {
    ver.iter()
        .zip(base)
        .filter(|(v, b)| v.is_mutant && v.verdict.refuted && !b.verdict.refuted)
        .map(|(v, _)| v.implementation.trim_start_matches("변이: ").to_string())
        .collect()
}

fn layer_0() -> MapRow {

    // 계산 층
    let (v, b) = exp_fixed::run(18, 32);
    let (orig, m, k) = count(&v);
    MapRow {
        layer: "계산 · 고정소수 exp".into(),
        column_idea: "5장 · 계산은 유리수로, 초월수는 구간으로 (나머지 사다리)".into(),
        spec_language: "반올림 · 부등식".into(),
        closure: "e^x를 유리수 구간에 가두고 출력과 정확히 비교 (10^4는 전수, 10^18은 범위 한정)".into(),
        original: orig,
        mutants: m,
        verifier_kills: k,
        baseline_kills: kills(&b),
        finding: format!("기준선이 놓친 것: {}", missed(&v, &b).join(", ")),
        cases: cases(&v),
        elapsed_ms: 0,
    }
}

fn layer_1() -> MapRow {
    // 정렬
    let (weak, strong, base) = sorting::run(5);
    let (orig, m, k) = count(&strong);
    let survived_weak: Vec<String> = weak
        .iter()
        .zip(&strong)
        .filter(|(w, s)| w.is_mutant && w.verdict.proved && s.verdict.refuted)
        .map(|(w, _)| w.implementation.trim_start_matches("변이: ").to_string())
        .collect();
    MapRow {
        layer: "집계 앞단 · 부동소수 정렬".into(),
        column_idea: "7장 · 모든 순서형 열거, 안정성은 명세에 있어야 판정된다".into(),
        spec_language: "순서 (약한 S1 / 강한 S2)".into(),
        closure: "NaN·동점·±0을 포함한 모든 보고 목록 전수, 패닉도 반례".into(),
        original: orig,
        mutants: m,
        verifier_kills: k,
        baseline_kills: kills(&base),
        finding: format!(
            "약한 명세 S1로는 {}개만 잡힘 · S2에서만 잡힌 것: {}",
            kills(&weak),
            survived_weak.join(", ")
        ),
        cases: cases(&weak) + cases(&strong),
        elapsed_ms: 0,
    }
}

fn layer_2() -> MapRow {
    // 집계 층
    let (v, b) = median::run(5);
    let (orig, m, k) = count(&v);
    let survived: Vec<String> = v
        .iter()
        .filter(|r| r.is_mutant && r.verdict.proved)
        .map(|r| r.implementation.trim_start_matches("변이: ").to_string())
        .collect();
    MapRow {
        layer: "집계 · 가중 중앙값".into(),
        column_idea: "7장 · 보고자 그래프 (마디 무게 = 지분)".into(),
        spec_language: "순서 (정직한 범위 안)".into(),
        closure: "보고자 수·지분·거짓 집합·극단값 방향의 모든 조합 전수".into(),
        original: orig,
        mutants: m,
        verifier_kills: k,
        baseline_kills: kills(&b),
        finding: format!("명세로 구별되지 않아 살아남음: {}", survived.join(", ")),
        cases: cases(&v),
        elapsed_ms: 0,
    }
}

fn layer_3() -> MapRow {
    // 머클 구현
    let (v, b) = merkle::run(40);
    let (orig, m, k) = count(&v);
    MapRow {
        layer: "자료 묶음 · 머클 구현".into(),
        column_idea: "7장 · 2의 거듭제곱 잎만 쓰는 기준선은 홀수 규칙 버그를 놓친다".into(),
        spec_language: "대수 (식이 같음)".into(),
        closure: "잎 1~40개 모든 크기에서 해시 바이트 정확 비교".into(),
        original: orig,
        mutants: m,
        verifier_kills: k,
        baseline_kills: kills(&b),
        finding: format!("기준선이 놓친 것: {}", missed(&v, &b).join(", ")),
        cases: cases(&v),
        elapsed_ms: 0,
    }
}

fn layer_4() -> MapRow {
    // 머클 명세 자체
    let specs = merkle_spec::run(6);
    let btc = &specs[0];
    let rfc = &specs[2];
    MapRow {
        layer: "자료 묶음 · 머클 명세 자체".into(),
        column_idea: "프롤로그 · 4장 전제 4: 참으로 접힌 값은 어디서 왔는지 잃는다".into(),
        spec_language: "명세의 성질 (단사성)".into(),
        closure: "작은 범위 전수 탐색으로 서로 다른 입력이 같은 루트로 접히는지 찾음".into(),
        original: "—".into(),
        mutants: 0,
        verifier_kills: 0,
        baseline_kills: 0,
        finding: format!(
            "비트코인 명세: 복제 접힘 {} (CVE-2012-2459 꼴) · 잎/노드 혼동 {} (CVE-2017-12842 꼴) · RFC 6962: 이 범위에서 {}",
            btc.duplicate.counterexample.as_ref().map(|c| c.r#where.clone()).unwrap_or("없음".into()),
            if btc.lift.refuted { "발견" } else { "없음" },
            if rfc.duplicate.proved && rfc.lift.proved { "둘 다 없음" } else { "발견" }
        ),
        cases: specs.iter().map(|r| r.duplicate.cases_checked + r.lift.cases_checked).sum(),
        elapsed_ms: 0,
    }
}

fn layer_5() -> MapRow {
    // 타원곡선
    let (v, b, _) = curve::run();
    let (orig, m, k) = count(&v);
    MapRow {
        layer: "서명 · 타원곡선 점 덧셈".into(),
        column_idea: "7장 · secp256k1 점 덧셈은 같음 술어의 층마다 증명".into(),
        spec_language: "대수 + 같음 술어 (군 공리)".into(),
        closure: format!("y² = x³ + 7 (mod {})의 모든 쌍·세 쌍, 층 8개마다", curve::P),
        original: orig,
        mutants: m,
        verifier_kills: k,
        baseline_kills: kills(&b),
        finding: format!("일반 위치 무작위 기준선이 놓친 것: {}", missed(&v, &b).join(", ")),
        cases: cases(&v),
        elapsed_ms: 0,
    }
}

fn layer_6() -> MapRow {
    // 진실 층
    let one = feeds::analyze(&feeds::parse_feeds(feeds::preset("one_fake")).unwrap(), 10);
    let shift = feeds::analyze(&feeds::parse_feeds(feeds::preset("asset_shift")).unwrap(), 10);
    MapRow {
        layer: "진실 · 시세 사이클".into(),
        column_idea: "7장 · 사이클이 증명의 근거, 없으면 세계 증인".into(),
        spec_language: "관측 일관성".into(),
        closure: "모든 단순 사이클의 환율 곱을 정확한 유리수로 비교".into(),
        original: "—".into(),
        mutants: 0,
        verifier_kills: 0,
        baseline_kills: 0,
        finding: format!(
            "피드 하나 조작 → {} · 자산 하나 통째로 이동 → {} (원리적으로 판정 불가)",
            one.localization,
            if shift.verdict.proved { "모든 사이클 통과" } else { "검출" }
        ),
        cases: (one.cycles.len() + shift.cycles.len()) as u64,
        elapsed_ms: 0,
    }
}

/// 모든 층을 동시에(층마다 스레드 하나) 돌리고, 층마다 걸린 시간을 적는다.
pub fn build() -> Vec<MapRow> {
    let layers: [fn() -> MapRow; 7] = [layer_0, layer_1, layer_2, layer_3, layer_4, layer_5, layer_6];
    std::thread::scope(|sc| {
        let handles: Vec<_> = layers
            .iter()
            .map(|&f| {
                sc.spawn(move || {
                    let t = std::time::Instant::now();
                    let mut row = f();
                    row.elapsed_ms = t.elapsed().as_millis();
                    row
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("층 판정 스레드 실패")).collect()
    })
}
