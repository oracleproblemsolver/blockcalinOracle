//! 감사 보고서 (Markdown) 와 CI 판정.
//!
//! 실용성: 검증 결과는 사람(감사 고객)과 기계(CI)가 둘 다 읽어야 한다.
//! - 사람에게는 Markdown 보고서: 요약 → 발견 사항(육하원칙) → 시험 강도 → 범위와 한계
//! - 기계에게는 종료 코드: 원본 구현 중 하나라도 '증명'이 아니면 실패(1)
//!
//! 보고서의 원칙은 칼럼 6장 그대로다. 결론은 검사한 범위를 넘지 않고,
//! '증명되지 않음'을 '틀림'으로 적지 않는다.

use crate::layers::{curve, exp_fixed, feeds, median, merkle, merkle_spec, sorting};
use crate::overview::{self, MapRow};
use crate::verdict::{FiveWOneH, Row};

/// CI 관문의 결과
pub struct Gate {
    pub passed: bool,
    /// 실패 이유 (원본 구현이 반례·미결인 층)
    pub failures: Vec<String>,
}

fn cx_block(c: &FiveWOneH) -> String {
    format!(
        "| 항목 | 내용 |\n|---|---|\n| 누가 | {} |\n| 무엇을 | {} |\n| 언제 | {} |\n| 어디서 | `{}` |\n| 왜 | {} |\n| 어떻게 | {} |\n",
        c.who, c.what, c.when, c.r#where, c.why, c.how
    )
}

/// 원본 구현 판정만 모아 CI 관문을 만든다.
pub fn gate(map: &[MapRow]) -> Gate {
    let failures: Vec<String> = map
        .iter()
        .filter(|r| r.original != "증명" && r.original != "—")
        .map(|r| format!("{}: 원본 구현 판정 = {}", r.layer, r.original))
        .collect();
    Gate { passed: failures.is_empty(), failures }
}

fn mutation_table(title: &str, ver: &[Row], base: &[Row]) -> String {
    let mut s = format!("#### {title}\n\n| 구현 | 검증기 | 기준선 | 검사한 경우 |\n|---|---|---|---|\n");
    for (v, b) in ver.iter().zip(base) {
        s += &format!(
            "| {}{} | {} | {} | {} |\n",
            v.implementation,
            if v.is_mutant { "" } else { " **(원본)**" },
            v.label,
            b.label,
            v.verdict.cases_checked
        );
    }
    s + "\n"
}

/// 전체 감사 보고서. `date`는 보고서에 찍을 날짜 문자열.
pub fn markdown(date: &str) -> (String, Gate) {
    let t0 = std::time::Instant::now();
    let map = overview::build();
    let g = gate(&map);
    let mut s = String::new();

    s += "# 블록체인 오라클 검증 보고서\n\n";
    s += &format!("- 작성일: {date}\n- 도구: oracle-verifier {}\n", env!("CARGO_PKG_VERSION"));
    s += &format!(
        "- CI 관문: **{}**\n\n",
        if g.passed { "통과 (모든 원본 구현이 검사 범위 안에서 증명됨)" } else { "실패" }
    );
    for f in &g.failures {
        s += &format!("  - {f}\n");
    }

    // 1. 요약: 명세 지도
    s += "## 1. 요약 — 명세 지도\n\n";
    s += "| 층 | 명세의 언어 | 원본 | 검증기가 잡은 변이체 | 기준선이 잡은 변이체 | 검사한 경우 | 시간 |\n|---|---|---|---|---|---|---|\n";
    for r in &map {
        let mk = |k: usize| if r.mutants > 0 { format!("{k}/{}", r.mutants) } else { "—".into() };
        s += &format!(
            "| {} | {} | {} | {} | {} | {} | {} ms |\n",
            r.layer, r.spec_language, r.original, mk(r.verifier_kills), mk(r.baseline_kills), r.cases, r.elapsed_ms
        );
    }
    s += "\n";
    for r in &map {
        s += &format!("- **{}** — {}\n", r.layer, r.finding);
    }

    // 2. 발견 사항
    s += "\n## 2. 발견 사항\n\n";
    let specs = merkle_spec::run(6);
    let mut n = 0;
    for row in &specs {
        for (kind, v) in [("복제 접힘", &row.duplicate), ("잎/노드 혼동", &row.lift)] {
            if let Some(c) = &v.counterexample {
                n += 1;
                s += &format!("### 발견 {n}. 머클 명세 `{}` — {kind}\n\n", row.spec);
                s += &format!("범위: {}\n\n", v.scope);
                s += &cx_block(c);
                s += "\n";
            }
        }
    }
    let one = feeds::analyze(&feeds::parse_feeds(feeds::preset("one_fake")).unwrap(), 10);
    if let Some(c) = &one.verdict.counterexample {
        n += 1;
        s += &format!("### 발견 {n}. 시세 피드 (예제: 피드 하나 조작)\n\n{}\n\n", one.localization);
        s += &cx_block(c);
        s += "\n";
    }

    // 3. 시험 강도 (변이 점수)
    s += "## 3. 시험 강도 — 정답과 변이체\n\n";
    s += "각 층에 일부러 망가뜨린 변이체를 넣고, 검증기와 흔한 기준선 시험이 각각 잡는지 비교했다.\n\n";
    let (v, b) = exp_fixed::run(18, 32);
    s += &mutation_table("계산 · 고정소수 exp (SCALE 10^18, 허용 32 ulp)", &v, &b);
    let (w, st, b) = sorting::run(5);
    s += &mutation_table("집계 앞단 · 정렬 (강한 명세 S2)", &st, &b);
    s += &mutation_table("집계 앞단 · 정렬 (약한 명세 S1)", &w, &b);
    let (v, b) = median::run(5);
    s += &mutation_table("집계 · 가중 중앙값", &v, &b);
    let (v, b) = merkle::run(40);
    s += &mutation_table("자료 묶음 · 머클 구현", &v, &b);
    let (v, b, layers) = curve::run();
    s += &mutation_table("서명 · 타원곡선 점 덧셈", &v, &b);
    s += "국소화 — 층별로 결과가 정답 구현과 다른 쌍 (다른 쌍 / 층의 쌍). 판정은 군 공리로 하고, 이 표는 원인 위치를 짚는 보조다:\n\n| 구현 | ";
    s += &curve::LAYERS.join(" | ");
    s += " |\n|---|";
    s += &"---|".repeat(curve::LAYERS.len());
    s += "\n";
    for l in &layers {
        s += &format!(
            "| {} | {} |\n",
            l.implementation,
            l.layers.iter().map(|(t, bad)| format!("{bad}/{t}")).collect::<Vec<_>>().join(" | ")
        );
    }

    // 4. 범위와 한계
    s += "\n## 4. 범위와 한계\n\n";
    s += "- 결론은 각 표에 적힌 범위 안에서만 성립한다. 범위 밖으로 넓히지 않는다.\n";
    s += "- 계산 층 SCALE 10^18은 전수가 아니다 (경계·2의 거듭제곱·결정적 표본). 10^4에서는 모든 입력을 확인했다.\n";
    s += &format!(
        "- 타원곡선은 secp256k1과 같은 꼴(y² = x³ + 7)의 작은 소수체 p = {} 위에서 확인했다. 코드 경로 버그는 p와 무관하게 드러나지만, 큰 수 산술(자리올림 등)의 버그는 이 판정의 범위 밖이다.\n",
        curve::P
    );
    s += "- 머클 명세 탐색은 해시 충돌이 아니라 **규칙이 서로 다른 입력을 접는지**만 찾는다.\n";
    s += "- 살아남은 변이체는 '맞다'는 뜻이 아니라 '이 명세로는 구별되지 않는다'는 뜻이다.\n";
    s += "- 시세 사이클 검사는 한 자산을 통째로 옮긴 거짓을 원리적으로 볼 수 없다 (세계 증인).\n";
    s += &format!("\n---\n보고서 생성 시간: {} ms\n", t0.elapsed().as_millis());

    (s, g)
}

/// 오늘 날짜 (UTC, YYYY-MM-DD). 외부 크레이트 없이 유닉스 시간에서 계산한다.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Howard Hinnant의 civil_from_days
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(original: &str) -> MapRow {
        MapRow {
            layer: "시험 층".into(),
            column_idea: String::new(),
            spec_language: String::new(),
            closure: String::new(),
            original: original.into(),
            mutants: 0,
            verifier_kills: 0,
            baseline_kills: 0,
            finding: String::new(),
            cases: 0,
            elapsed_ms: 0,
        }
    }

    #[test]
    fn gate_fails_on_refuted_or_undecided_original() {
        assert!(gate(&[row("증명"), row("—")]).passed);
        assert!(!gate(&[row("증명"), row("반례")]).passed);
        assert!(!gate(&[row("미결")]).passed, "증명되지 않음도 관문을 통과하지 못한다");
    }

    #[test]
    fn report_has_all_sections() {
        let (md, g) = markdown("2026-01-01");
        assert!(g.passed);
        for h in ["## 1. 요약", "## 2. 발견 사항", "## 3. 시험 강도", "## 4. 범위와 한계", "CVE-2012-2459"] {
            assert!(md.contains(h), "보고서에 '{h}'가 있어야 한다");
        }
    }
}
