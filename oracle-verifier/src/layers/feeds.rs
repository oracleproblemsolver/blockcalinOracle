//! 진실 층: 시세 그래프의 사이클로 거짓 피드를 찾는다.
//!
//! 피드 하나는 "1 A = r B"라는 변(A→B, 무게 r)이다. 정직한 세계에서는 어떤 사이클을
//! 돌아도 환율의 곱이 1이어야 한다 (A→B→C→A: r_AB · r_BC · r_CA = 1).
//!
//! 칼럼 7장의 세 가지 결론을 그대로 구현한다.
//!   1. 사이클이 있으면 그 사이클이 증명의 근거가 된다 (곱이 1인지 정확한 유리수로 본다).
//!   2. 거짓 피드의 위치는, 그 변을 빼면 모든 사이클이 맞고 그런 변이 하나뿐일 때 하나로 정해진다.
//!   3. 한 자산의 피드를 모두 같은 배율로 바꾼 거짓은 가를 수 없다. 그 자산이 실제로
//!      그 값인 다른 정직한 세계가 같은 관측을 내기 때문이다 (세계 증인).

use std::collections::BTreeSet;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed};
use serde::Serialize;

use crate::verdict::{FiveWOneH, Verdict};

#[derive(Debug, Clone, Serialize)]
pub struct Feed {
    pub from: String,
    pub to: String,
    /// 1 from = rate to. 정확한 유리수 (예: "3/2", "1.25")
    pub rate: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CycleCheck {
    /// 사이클을 이루는 피드 번호들 (0부터)
    pub edges: Vec<usize>,
    /// 사람이 읽는 경로: A → B → C → A
    pub path: String,
    /// 환율 곱 (정확한 유리수 문자열)
    pub product: String,
    pub consistent: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FeedReport {
    pub verdict: Verdict,
    pub cycles: Vec<CycleCheck>,
    /// 어떤 사이클에도 속하지 않아 판정할 근거가 없는 피드
    pub unverifiable: Vec<usize>,
    /// 빼면 모든 사이클이 맞게 되는 피드 (거짓 후보)
    pub suspects: Vec<usize>,
    /// 위치에 대한 결론 한 줄
    pub localization: String,
}

/// "1.25", "3/2", "2" 같은 문자열을 정확한 유리수로 읽는다. 부동소수를 거치지 않는다.
pub fn parse_rational(s: &str) -> Result<BigRational, String> {
    let s = s.trim();
    if let Some((a, b)) = s.split_once('/') {
        let a: BigInt = a.trim().parse().map_err(|_| format!("분자를 읽을 수 없음: {s}"))?;
        let b: BigInt = b.trim().parse().map_err(|_| format!("분모를 읽을 수 없음: {s}"))?;
        if b == BigInt::from(0) {
            return Err("분모가 0".into());
        }
        return Ok(BigRational::new(a, b));
    }
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    let digits = format!("{int}{frac}");
    let num: BigInt = digits.parse().map_err(|_| format!("수를 읽을 수 없음: {s}"))?;
    let den = BigInt::from(10).pow(frac.len() as u32);
    Ok(BigRational::new(num, den))
}

/// 텍스트 한 줄 = 피드 하나: "A B 1.25" 또는 "A/B = 1.25"
pub fn parse_feeds(text: &str) -> Result<Vec<Feed>, String> {
    let mut out = vec![];
    for (ln, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap().trim();
        if line.is_empty() {
            continue;
        }
        let cleaned = line.replace(['/', '='], " ");
        let parts: Vec<&str> = cleaned.split_whitespace().collect();
        if parts.len() != 3 {
            return Err(format!("{}번째 줄을 읽을 수 없음: '{line}' (형식: A B 1.25)", ln + 1));
        }
        parse_rational(parts[2]).map_err(|e| format!("{}번째 줄: {e}", ln + 1))?;
        out.push(Feed { from: parts[0].into(), to: parts[1].into(), rate: parts[2].into() });
    }
    Ok(out)
}

/// 사이클 탐색 중인 상태: (현재 정점, 지나온 변(번호, 정방향), 방문한 정점)
type SearchState = (usize, Vec<(usize, bool)>, Vec<usize>);

/// 무방향 그래프의 모든 단순 사이클을 변 번호 집합으로 찾는다 (자산 수가 작다는 전제).
fn simple_cycles(feeds: &[Feed]) -> Vec<Vec<(usize, bool)>> {
    // 정점 목록
    let nodes: Vec<String> = feeds
        .iter()
        .flat_map(|f| [f.from.clone(), f.to.clone()])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let idx = |s: &str| nodes.iter().position(|n| n == s).unwrap();
    // 인접 목록: (이웃, 변 번호, 정방향이면 true)
    let mut adj = vec![vec![]; nodes.len()];
    for (e, f) in feeds.iter().enumerate() {
        let (u, v) = (idx(&f.from), idx(&f.to));
        adj[u].push((v, e, true));
        adj[v].push((u, e, false));
    }
    let mut seen = BTreeSet::new();
    let mut cycles = vec![];
    // 각 시작점 s에서, s보다 큰 정점만 거쳐 s로 돌아오는 경로를 찾는다 (중복 방지)
    for s in 0..nodes.len() {
        let mut stack: Vec<SearchState> = vec![(s, vec![], vec![s])];
        while let Some((u, path, visited)) = stack.pop() {
            for &(v, e, fwd) in &adj[u] {
                if path.iter().any(|&(pe, _)| pe == e) {
                    continue; // 같은 변을 두 번 쓰지 않는다
                }
                if v == s && !path.is_empty() {
                    let mut c = path.clone();
                    c.push((e, fwd));
                    let key: BTreeSet<usize> = c.iter().map(|&(e, _)| e).collect();
                    if seen.insert(key) {
                        cycles.push(c);
                    }
                } else if v > s && !visited.contains(&v) {
                    let mut p = path.clone();
                    p.push((e, fwd));
                    let mut vis = visited.clone();
                    vis.push(v);
                    stack.push((v, p, vis));
                }
            }
        }
    }
    cycles
}

fn cycle_product(feeds: &[Feed], c: &[(usize, bool)]) -> BigRational {
    let mut p = BigRational::one();
    for &(e, fwd) in c {
        let r = parse_rational(&feeds[e].rate).unwrap();
        p = if fwd { p * r } else { p / r };
    }
    p
}

fn cycle_path(feeds: &[Feed], c: &[(usize, bool)]) -> String {
    let mut s = String::new();
    for (i, &(e, fwd)) in c.iter().enumerate() {
        let (a, b) = if fwd { (&feeds[e].from, &feeds[e].to) } else { (&feeds[e].to, &feeds[e].from) };
        if i == 0 {
            s.push_str(a);
        }
        s.push_str(" → ");
        s.push_str(b);
    }
    s
}

/// tol_bps: 허용 오차 (bp, 1bp = 0.01%). |곱 − 1| ≤ tol 이면 맞는 사이클로 본다.
pub fn analyze(feeds: &[Feed], tol_bps: u64) -> FeedReport {
    let tol = BigRational::new(BigInt::from(tol_bps), BigInt::from(10_000));
    let ok = |p: &BigRational| (p - BigRational::one()).abs() <= tol;

    let cycles = simple_cycles(feeds);
    let checks: Vec<CycleCheck> = cycles
        .iter()
        .map(|c| {
            let p = cycle_product(feeds, c);
            CycleCheck {
                edges: c.iter().map(|&(e, _)| e).collect(),
                path: cycle_path(feeds, c),
                product: p.to_string(),
                consistent: ok(&p),
            }
        })
        .collect();

    let on_cycle: BTreeSet<usize> = checks.iter().flat_map(|c| c.edges.clone()).collect();
    let unverifiable: Vec<usize> = (0..feeds.len()).filter(|e| !on_cycle.contains(e)).collect();

    // 거짓 후보: 그 변을 포함하지 않는 사이클은 모두 맞고, 그 변을 포함한 사이클이
    // 틀린 사이클을 전부 덮는 변.
    let bad: Vec<&CycleCheck> = checks.iter().filter(|c| !c.consistent).collect();
    let suspects: Vec<usize> = if bad.is_empty() {
        vec![]
    } else {
        (0..feeds.len())
            .filter(|e| {
                bad.iter().all(|c| c.edges.contains(e))
                    && checks.iter().filter(|c| !c.edges.contains(e)).all(|c| c.consistent)
            })
            .collect()
    };

    let n_cases = checks.len() as u64;
    let scope = format!("피드 {}개가 이루는 단순 사이클 {}개 전부, 허용 {} bp", feeds.len(), n_cases, tol_bps);

    let (verdict, localization) = if let Some(first) = bad.first() {
        let loc = match suspects.len() {
            1 => format!(
                "거짓 피드 위치 확정: #{} ({}/{}) — 이 피드를 빼면 모든 사이클이 맞고, 그런 피드는 하나뿐",
                suspects[0], feeds[suspects[0]].from, feeds[suspects[0]].to
            ),
            0 => "단일 피드로는 설명되지 않음: 거짓 피드가 둘 이상".into(),
            _ => format!(
                "위치 미정: 후보 {:?}. 어느 쪽이 거짓인 세계도 같은 관측을 내므로 사이클만으로는 가를 수 없음",
                suspects
            ),
        };
        let cx = FiveWOneH {
            who: "피드 집합".into(),
            what: "모든 사이클에서 환율의 곱 = 1 (허용 오차 안)".into(),
            when: format!("사이클 {}개 중 {}개가 어긋남", checks.len(), bad.len()),
            r#where: first.path.clone(),
            why: format!("환율 곱 = {} (1에서 허용 {} bp보다 더 벗어남)", first.product, tol_bps),
            how: "같은 피드 값으로 사이클 곱을 다시 계산하면 같은 값이 나온다 (정확한 유리수)".into(),
        };
        (Verdict::refuted(&scope, n_cases, cx, vec![loc.clone()]), loc)
    } else if checks.is_empty() {
        let loc = "사이클이 없음: 비교할 식이 없어 어떤 피드도 판정할 수 없다".to_string();
        (Verdict::undecided(&scope, 0, vec![loc.clone()]), loc)
    } else {
        let mut notes = vec!["모든 사이클의 환율 곱이 허용 오차 안".to_string()];
        if !unverifiable.is_empty() {
            notes.push(format!("사이클 밖 피드 {:?}는 근거가 없어 판정하지 않음", unverifiable));
        }
        notes.push(
            "주의: 한 자산의 피드를 모두 같은 배율로 바꾼 거짓은 사이클 곱에서 상쇄되어 보이지 않는다 (세계 증인)"
                .into(),
        );
        let loc = "어긋난 사이클 없음".to_string();
        (Verdict::proved(&scope, n_cases, notes), loc)
    };

    FeedReport { verdict, cycles: checks, unverifiable, suspects, localization }
}

/// UI의 예제 세계들
pub fn preset(name: &str) -> &'static str {
    match name {
        "one_fake" => "# B/C 피드 하나만 2% 부풀림\nA B 2\nB C 1.53\nA C 3\nC D 4\nA D 12\nB D 6\n",
        "asset_shift" => {
            "# A 자산의 모든 피드를 같은 배율(1.1)로 바꿈: 사이클에서 상쇄되어 가를 수 없음\nA B 2.2\nB C 1.5\nA C 3.3\nC D 4\nA D 13.2\nB D 6\n"
        }
        "two_fakes" => "# 서로 다른 피드 두 개를 조작\nA B 2.1\nB C 1.5\nA C 3\nC D 4.2\nA D 12\nB D 6\n",
        "tree" => "# 사이클이 없는 피드: 판정 근거 없음\nA B 2\nB C 1.5\nC D 4\n",
        _ => "# 정직한 세계: A=12, B=6, C=4, D=1 (달러 기준)\nA B 2\nB C 1.5\nA C 3\nC D 4\nA D 12\nB D 6\n",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets() {
        let r = analyze(&parse_feeds(preset("honest")).unwrap(), 0);
        assert!(r.verdict.proved);
        let r = analyze(&parse_feeds(preset("one_fake")).unwrap(), 10);
        assert!(r.verdict.refuted && r.suspects == vec![1]);
        // 자산 하나를 통째로 옮긴 거짓은 보이지 않는다
        let r = analyze(&parse_feeds(preset("asset_shift")).unwrap(), 0);
        assert!(r.verdict.proved);
        let r = analyze(&parse_feeds(preset("tree")).unwrap(), 0);
        assert!(!r.verdict.proved && !r.verdict.refuted);
    }

    #[test]
    fn exact_parse() {
        assert_eq!(parse_rational("1.25").unwrap(), BigRational::new(5.into(), 4.into()));
        assert_eq!(parse_rational("3/6").unwrap(), BigRational::new(1.into(), 2.into()));
    }
}
