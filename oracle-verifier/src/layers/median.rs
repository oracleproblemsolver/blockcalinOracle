//! 집계 층: 보고자 그래프의 가중 중앙값을 전수로 판정한다.
//!
//! 오라클은 여러 보고자(노드)가 낸 값을 하나로 모은다. 보고자마다 지분(무게)이 있다.
//! 명세(칼럼 7장):
//!   거짓 보고자의 지분 합이 전체의 1/2 미만이면,
//!   집계 결과는 정직한 보고값의 [최소, 최대] 안에 있어야 한다.
//!
//! 판정 방법: 보고자 수 2~N, 지분 {1,2,3}의 모든 조합, 거짓 보고자 집합의 모든 조합,
//! 거짓 보고자가 낼 수 있는 극단값(아주 작게/아주 크게)의 모든 조합을 빠짐없이 돌린다.
//! 표본이 아니라 전수이므로, 이 범위 안의 반례는 하나도 빠지지 않는다.

use crate::verdict::{FiveWOneH, Row, Verdict};

/// 보고 하나: (보고값, 지분)
pub type Report = (i64, u64);
/// 집계 구현의 꼴
pub type AggImpl = fn(&[Report]) -> i64;

// ---------------------------------------------------------------------------
// 구현들
// ---------------------------------------------------------------------------

/// 정답: 하위 가중 중앙값. 값으로 정렬한 뒤 누적 지분이 절반 이상이 되는 첫 값.
pub fn weighted_median(r: &[Report]) -> i64 {
    let mut v = r.to_vec();
    v.sort_by_key(|&(val, _)| val);
    let total: u64 = v.iter().map(|&(_, w)| w).sum();
    let mut acc = 0u64;
    for &(val, w) in &v {
        acc += w;
        if 2 * acc >= total {
            return val;
        }
    }
    v.last().unwrap().0
}

/// 변이: 지분을 무시한 보통 중앙값 (보고자 수로만 다수결).
fn plain_median(r: &[Report]) -> i64 {
    let mut v: Vec<i64> = r.iter().map(|&(x, _)| x).collect();
    v.sort_unstable();
    v[(v.len() - 1) / 2]
}

/// 변이: 지분 가중 평균. 극단값 하나가 평균을 끌고 간다.
fn weighted_mean(r: &[Report]) -> i64 {
    let total: i128 = r.iter().map(|&(_, w)| w as i128).sum();
    let s: i128 = r.iter().map(|&(x, w)| x as i128 * w as i128).sum();
    (s / total) as i64
}

/// 변이: 정렬을 빠뜨렸다. 도착 순서대로 누적한다.
fn unsorted_median(r: &[Report]) -> i64 {
    let total: u64 = r.iter().map(|&(_, w)| w).sum();
    let mut acc = 0u64;
    for &(val, w) in r {
        acc += w;
        if 2 * acc >= total {
            return val;
        }
    }
    r.last().unwrap().0
}

/// 변이(살아남음): `>=` 를 `>` 로 바꿨다 = 상위 가중 중앙값.
/// 이 명세(정직한 범위 안)로는 정답과 구별되지 않는다. 버그인지 아닌지는
/// "하위 중앙값을 써야 한다"는 더 강한 명세가 있어야만 말할 수 있다.
fn upper_median(r: &[Report]) -> i64 {
    let mut v = r.to_vec();
    v.sort_by_key(|&(val, _)| val);
    let total: u64 = v.iter().map(|&(_, w)| w).sum();
    let mut acc = 0u64;
    for &(val, w) in &v {
        acc += w;
        if 2 * acc > total {
            return val;
        }
    }
    v.last().unwrap().0
}

/// 변이: 가장 큰 지분을 가진 보고자 한 명의 값을 그대로 쓴다 (그 한 명이 거짓이면 끝).
fn max_stake(r: &[Report]) -> i64 {
    r.iter().max_by_key(|&&(_, w)| w).unwrap().0
}

pub const IMPLS: &[(&str, bool, AggImpl)] = &[
    ("정답: 하위 가중 중앙값", false, weighted_median),
    ("변이: 지분 무시 중앙값", true, plain_median),
    ("변이: 지분 가중 평균", true, weighted_mean),
    ("변이: 정렬 빠뜨림", true, unsorted_median),
    ("변이: >= 를 > 로 (상위 중앙값)", true, upper_median),
    ("변이: 최대 지분 보고자 값", true, max_stake),
];

// ---------------------------------------------------------------------------
// 전수 판정
// ---------------------------------------------------------------------------

const LOW: i64 = -1_000_000; // 거짓 보고자가 낼 수 있는 극단값
const HIGH: i64 = 1_000_000;

/// 정직한 보고자 i의 값. 서로 다르게 두어야 순서 버그가 드러난다.
fn honest_value(i: usize) -> i64 {
    // 보고자 순서와 값 순서를 일부러 어긋나게 섞는다 (정렬 버그를 드러내기 위해)
    [104, 101, 105, 100, 103, 102, 106, 107][i]
}

/// 검증기: 보고자 2..=max_n명의 모든 경우.
fn exhaustive(f: AggImpl, name: &str, max_n: usize) -> Verdict {
    let mut cases = 0u64;
    for n in 2..=max_n {
        // 지분 {1,2,3}^n
        for stake_code in 0..3usize.pow(n as u32) {
            let stakes: Vec<u64> = (0..n).map(|i| (stake_code / 3usize.pow(i as u32) % 3) as u64 + 1).collect();
            let total: u64 = stakes.iter().sum();
            // 거짓 보고자 집합 (비트마스크). 정직한 보고자가 최소 한 명은 있어야 한다.
            for mask in 0..(1u32 << n) {
                if mask == (1 << n) - 1 {
                    continue;
                }
                let bad_stake: u64 = (0..n).filter(|&i| mask >> i & 1 == 1).map(|i| stakes[i]).sum();
                if 2 * bad_stake >= total {
                    continue; // 전제(거짓 지분 < 1/2)를 만족하지 않는 경우는 명세 밖
                }
                let bad: Vec<usize> = (0..n).filter(|&i| mask >> i & 1 == 1).collect();
                // 거짓 보고자마다 LOW 또는 HIGH
                for side in 0..(1u32 << bad.len()) {
                    cases += 1;
                    let mut reports: Vec<Report> = (0..n).map(|i| (honest_value(i), stakes[i])).collect();
                    for (j, &i) in bad.iter().enumerate() {
                        reports[i].0 = if side >> j & 1 == 1 { HIGH } else { LOW };
                    }
                    let honest: Vec<i64> = (0..n).filter(|&i| mask >> i & 1 == 0).map(honest_value).collect();
                    let (lo, hi) = (*honest.iter().min().unwrap(), *honest.iter().max().unwrap());
                    let out = f(&reports);
                    if out < lo || out > hi {
                        let cx = FiveWOneH {
                            who: name.to_string(),
                            what: "거짓 지분 < 1/2 ⇒ 집계값 ∈ [정직한 최소, 정직한 최대]".into(),
                            when: format!("{cases}번째 경우 (보고자 {n}명)"),
                            r#where: format!("보고(값, 지분) = {:?}, 거짓 보고자 = {:?}", reports, bad),
                            why: format!(
                                "집계값 {out}이 정직한 범위 [{lo}, {hi}] 밖 (거짓 지분 {bad_stake}/{total})"
                            ),
                            how: format!("aggregate({:?})를 호출하면 {out}이 나온다", reports),
                        };
                        return Verdict::refuted(scope(max_n), cases, cx, vec![]);
                    }
                }
            }
        }
    }
    Verdict::proved(
        scope(max_n),
        cases,
        vec![
            "보고자 수·지분·거짓 집합·극단값 방향의 모든 조합을 전수로 확인".into(),
            "명세는 '정직한 범위 안'까지만 말한다. 그보다 강한 성질(하위/상위 중앙값 구분)은 판정하지 않는다".into(),
        ],
    )
}

fn scope(max_n: usize) -> String {
    format!("보고자 2~{max_n}명, 지분 {{1,2,3}}, 거짓 보고자 극단값 ±10^6의 모든 조합 (전수)")
}

/// 기준선: 정직한 보고만으로 시험한다 (흔한 단위 테스트 방식).
fn baseline(f: AggImpl, name: &str) -> Verdict {
    let tests: Vec<Vec<Report>> = vec![
        vec![(100, 1), (102, 1), (101, 1)],
        vec![(100, 2), (110, 1)],
        vec![(105, 1), (100, 3), (103, 2), (101, 1)],
    ];
    for (i, t) in tests.iter().enumerate() {
        let lo = t.iter().map(|r| r.0).min().unwrap();
        let hi = t.iter().map(|r| r.0).max().unwrap();
        let out = f(t);
        if out < lo || out > hi {
            let cx = FiveWOneH {
                who: name.into(),
                what: "집계값 ∈ [보고 최소, 보고 최대]".into(),
                when: format!("{}번째 단위 테스트", i + 1),
                r#where: format!("{t:?}"),
                why: format!("{out}이 [{lo}, {hi}] 밖"),
                how: format!("aggregate({t:?})"),
            };
            return Verdict::refuted("정직한 보고만 있는 단위 테스트 3개 (기준선)", (i + 1) as u64, cx, vec![]);
        }
    }
    Verdict::proved("정직한 보고만 있는 단위 테스트 3개 (기준선)", tests.len() as u64, vec![])
}

/// **공개 API**: 사용자의 집계 함수 하나를 판정한다 (보고자 2..=max_n명 전수).
pub fn verify(f: AggImpl, name: &str, max_n: usize) -> Verdict {
    exhaustive(f, name, max_n.clamp(2, 7))
}

pub fn run(max_n: usize) -> (Vec<Row>, Vec<Row>) {
    let max_n = max_n.clamp(2, 7);
    let ver = IMPLS.iter().map(|&(n, m, f)| Row::new(n, m, exhaustive(f, n, max_n))).collect();
    let base = IMPLS.iter().map(|&(n, m, f)| Row::new(n, m, baseline(f, n))).collect();
    (ver, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        let (rows, _) = run(5);
        assert!(rows[0].verdict.proved);
        // 상위 중앙값은 이 명세로는 살아남아야 한다 (명세 동치)
        let upper = rows.iter().find(|r| r.implementation.contains("상위")).unwrap();
        assert!(upper.verdict.proved);
        for r in rows.iter().filter(|r| r.is_mutant && !r.implementation.contains("상위")) {
            assert!(r.verdict.refuted, "{}", r.implementation);
        }
    }
}
