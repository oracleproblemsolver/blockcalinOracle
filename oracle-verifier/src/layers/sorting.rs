//! 체인 밖 오라클 노드의 보고값 정렬: NaN·동점·±0을 포함한 모든 순서형을 전수로 판정한다.
//!
//! 가중 중앙값(집계 층)은 정렬을 전제로 한다. 온체인 계산은 정수지만, 그 앞단의 체인 밖
//! 노드는 거래소 API에서 받은 가격을 부동소수로 정렬하는 경우가 많다. 부동소수에는
//! NaN(어떤 값과도 비교가 안 됨), −0.0 = +0.0, 무한대가 있어서 "그냥 정렬"이 깨지기 쉽다.
//!
//! 칼럼 7장: "정렬·탐색은 크기 n의 모든 순서형을 열거했고, 안정성을 깨는 변이체가 통과한
//! 것은 명세에 안정성이 없었기 때문이다." 그래서 명세를 둘로 나눠 나란히 판정한다.
//!
//!   약한 명세 S1: NaN 보고는 버리고, 나머지 보고는 빠짐·중복 없이 모두 남기며, 값이 오름차순
//!   강한 명세 S2: S1 + 값이 같은 보고(−0.0 = +0.0 포함)는 들어온 순서를 지킨다 (안정)
//!
//! 같은 변이체가 S1에서는 살아남고 S2에서만 잡히면, 그 차이는 검증기의 힘이 아니라
//! **명세의 힘**이다.

use std::cmp::Ordering;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::verdict::{FiveWOneH, Row, Verdict};

/// 보고 하나: (가격, 보고자 번호)
pub type Report = (f64, usize);
pub type SortImpl = fn(&[Report]) -> Vec<Report>;

// ---------------------------------------------------------------------------
// 구현들
// ---------------------------------------------------------------------------

/// 정답: NaN을 먼저 버리고, 안정 정렬(sort_by)로 값 순서대로 정렬한다.
pub fn sort_correct(r: &[Report]) -> Vec<Report> {
    let mut v: Vec<Report> = r.iter().copied().filter(|x| !x.0.is_nan()).collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap()); // NaN이 없으므로 unwrap은 안전
    v
}

/// 변이: NaN을 거르지 않고 partial_cmp().unwrap() → NaN 보고 하나에 노드가 패닉.
fn sort_unwrap(r: &[Report]) -> Vec<Report> {
    let mut v = r.to_vec();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    v
}

/// 변이: 패닉을 피하려고 비교 불가를 Equal로 둔다. 전순서가 깨져 정렬 결과가 틀리거나
/// (Rust 1.81+) 정렬 함수가 패닉한다. NaN도 결과에 남는다.
fn sort_unwrap_or_equal(r: &[Report]) -> Vec<Report> {
    let mut v = r.to_vec();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    v
}

/// 변이: total_cmp로 전순서를 만들었지만 NaN을 버리지 않았다 (NaN이 끝에 남음).
fn sort_total_keep_nan(r: &[Report]) -> Vec<Report> {
    let mut v = r.to_vec();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// 변이: NaN은 버렸지만 total_cmp로 정렬해 −0.0을 +0.0보다 앞으로 보낸다.
/// IEEE에서 두 값은 같으므로, 순서가 바뀌는 것은 안정성 위반이다 (S1은 통과, S2에서 반례).
fn sort_total_zero(r: &[Report]) -> Vec<Report> {
    let mut v: Vec<Report> = r.iter().copied().filter(|x| !x.0.is_nan()).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

/// 변이: 손으로 짠 선택 정렬. 자리를 맞바꾸므로 불안정하다 (S1은 통과, S2에서 반례).
fn sort_selection(r: &[Report]) -> Vec<Report> {
    let mut v: Vec<Report> = r.iter().copied().filter(|x| !x.0.is_nan()).collect();
    for i in 0..v.len() {
        let mut min = i;
        for j in i + 1..v.len() {
            if v[j].0 < v[min].0 {
                min = j;
            }
        }
        v.swap(i, min);
    }
    v
}

/// 변이: 정렬 뒤 같은 가격을 중복으로 보고 지웠다. 보고가 사라져 중앙값의 지분이 바뀐다.
fn sort_dedup(r: &[Report]) -> Vec<Report> {
    let mut v = sort_correct(r);
    v.dedup_by(|a, b| a.0 == b.0);
    v
}

/// 변이: 고정소수로 옮기려고 정수로 잘라서 비교했다 (1.0과 1.5가 같은 값이 됨).
fn sort_truncate(r: &[Report]) -> Vec<Report> {
    let mut v: Vec<Report> = r.iter().copied().filter(|x| !x.0.is_nan()).collect();
    v.sort_by_key(|x| x.0 as i64);
    v
}

pub const IMPLS: &[(&str, bool, SortImpl)] = &[
    ("정답: NaN 제거 후 안정 정렬", false, sort_correct),
    ("변이: partial_cmp().unwrap()", true, sort_unwrap),
    ("변이: 비교 불가를 Equal로", true, sort_unwrap_or_equal),
    ("변이: total_cmp, NaN 안 버림", true, sort_total_keep_nan),
    ("변이: total_cmp로 −0 < +0", true, sort_total_zero),
    ("변이: 손으로 짠 선택 정렬", true, sort_selection),
    ("변이: 같은 가격 중복 제거", true, sort_dedup),
    ("변이: 정수로 잘라 비교", true, sort_truncate),
];

// ---------------------------------------------------------------------------
// 명세
// ---------------------------------------------------------------------------

/// 값의 풀. 동점(같은 값 반복), ±0, NaN, 무한대, 정수로 자르면 같아지는 두 값.
const POOL: [f64; 6] = [1.5, 1.0, -0.0, 0.0, f64::NAN, f64::INFINITY];

fn show(r: &[Report]) -> String {
    let f = |x: f64| {
        if x.is_nan() {
            "NaN".into()
        } else if x == 0.0 && x.is_sign_negative() {
            "−0".into()
        } else {
            format!("{x}")
        }
    };
    format!("[{}]", r.iter().map(|&(x, id)| format!("{}#{id}", f(x))).collect::<Vec<_>>().join(", "))
}

/// S1 위반이면 Some(이유)
fn violates_s1(input: &[Report], out: &[Report]) -> Option<String> {
    // 빠짐·중복 없음: 출력 보고자 번호 집합 = 입력에서 NaN 아닌 보고자 번호 집합
    let mut want: Vec<usize> = input.iter().filter(|x| !x.0.is_nan()).map(|x| x.1).collect();
    let mut got: Vec<usize> = out.iter().map(|x| x.1).collect();
    if out.iter().any(|x| x.0.is_nan()) {
        return Some("NaN 보고가 결과에 남음".into());
    }
    want.sort_unstable();
    got.sort_unstable();
    if want != got {
        return Some(format!("보고가 빠지거나 늘어남: 기대 보고자 {want:?}, 결과 보고자 {got:?}"));
    }
    // 각 보고자의 값이 그대로인가
    for &(x, id) in out {
        if input[id].0.to_bits() != x.to_bits() {
            return Some(format!("보고자 #{id}의 값이 바뀜"));
        }
    }
    // NaN을 생각해 `>` 대신 `!(<=)`로 쓴다
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    let bad = out.windows(2).find(|w| !(w[0].0 <= w[1].0));
    if let Some(w) = bad {
        return Some(format!("오름차순이 아님: {} 다음에 {}", w[0].0, w[1].0));
    }
    None
}

/// S2 위반이면 Some(이유) (S1 위반도 포함)
fn violates_s2(input: &[Report], out: &[Report]) -> Option<String> {
    if let Some(e) = violates_s1(input, out) {
        return Some(e);
    }
    if let Some(w) = out.windows(2).find(|w| w[0].0 == w[1].0 && w[0].1 > w[1].1) {
        return Some(format!(
            "같은 값({} = {})인 보고 #{}와 #{}의 순서가 뒤바뀜",
            w[0].0, w[1].0, w[0].1, w[1].1
        ));
    }
    None
}

type Spec = fn(&[Report], &[Report]) -> Option<String>;

fn judge(f: SortImpl, name: &str, inputs: &[Vec<Report>], spec: Spec, spec_name: &str, scope: &str) -> Verdict {
    for (i, input) in inputs.iter().enumerate() {
        // 패닉도 반례다: 노드 하나가 죽으면 그 라운드의 보고가 빠진다
        let out = catch_unwind(AssertUnwindSafe(|| f(input)));
        let why = match out {
            Err(e) => Some(format!(
                "패닉: {}",
                e.downcast_ref::<&str>().map(|s| s.to_string())
                    .or_else(|| e.downcast_ref::<String>().cloned())
                    .unwrap_or_else(|| "알 수 없음".into())
            )),
            Ok(o) => spec(input, &o).map(|w| format!("{w} · 결과 {}", show(&o))),
        };
        if let Some(why) = why {
            let cx = FiveWOneH {
                who: name.into(),
                what: spec_name.into(),
                when: format!("{}번째 입력", i + 1),
                r#where: format!("보고 {} (값#보고자)", show(input)),
                why,
                how: "같은 보고 목록으로 다시 정렬하면 같은 결과 (결정적)".into(),
            };
            return Verdict::refuted(scope, (i + 1) as u64, cx, vec![]);
        }
    }
    Verdict::proved(scope, inputs.len() as u64, vec![])
}

fn all_inputs(max_n: usize) -> Vec<Vec<Report>> {
    let mut out = vec![];
    for n in 1..=max_n {
        for code in 0..POOL.len().pow(n as u32) {
            out.push((0..n).map(|i| (POOL[code / POOL.len().pow(i as u32) % POOL.len()], i)).collect());
        }
    }
    out
}

/// 정렬 판정용 패닉 출력을 끈다 (반례로 잡을 것이므로 표준 오류에 찍을 필요가 없다)
pub fn quiet_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::panic::set_hook(Box::new(|_| {})));
}

/// **공개 API**: 사용자의 정렬 함수 하나를 판정한다. `stable = true`면 강한 명세 S2.
pub fn verify(f: SortImpl, name: &str, max_n: usize, stable: bool) -> Verdict {
    quiet_panics();
    let inputs = all_inputs(max_n.clamp(2, 6));
    let scope = format!("NaN·동점·±0 포함 길이 1~{}의 모든 보고 목록 (전수)", max_n.clamp(2, 6));
    if stable {
        judge(f, name, &inputs, violates_s2, "S2: 안정 정렬", &scope)
    } else {
        judge(f, name, &inputs, violates_s1, "S1: NaN 제거 · 보고 보존 · 오름차순", &scope)
    }
}

/// 반환: (약한 명세 판정, 강한 명세 판정, 기준선)
pub fn run(max_n: usize) -> (Vec<Row>, Vec<Row>, Vec<Row>) {
    quiet_panics();
    let max_n = max_n.clamp(2, 6);
    let inputs = all_inputs(max_n);
    let scope = format!(
        "값 {{1.5, 1.0, −0, +0, NaN, ∞}}로 만든 길이 1~{max_n}의 모든 보고 목록 {}개 (전수)",
        inputs.len()
    );
    let base_inputs: Vec<Vec<Report>> = vec![
        vec![(3.2, 0), (1.1, 1), (2.5, 2)],
        vec![(100.0, 0), (99.5, 1)],
        vec![(0.5, 0), (2.0, 1), (1.25, 2), (7.75, 3)],
    ];
    let bscope = "서로 다른 보통 가격만 있는 단위 테스트 3개 (기준선)";
    let s1 = "S1: NaN 제거 · 보고 보존 · 오름차순";
    let s2 = "S2: S1 + 같은 값은 들어온 순서 유지 (안정)";
    let mut weak = vec![];
    let mut strong = vec![];
    let mut base = vec![];
    for &(name, mutant, f) in IMPLS {
        weak.push(Row::new(name, mutant, judge(f, name, &inputs, violates_s1, s1, &scope)));
        strong.push(Row::new(name, mutant, judge(f, name, &inputs, violates_s2, s2, &scope)));
        base.push(Row::new(name, mutant, judge(f, name, &base_inputs, violates_s1, s1, bscope)));
    }
    (weak, strong, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        let (weak, strong, base) = run(4);
        assert!(weak[0].verdict.proved && strong[0].verdict.proved);
        // 약한 명세에서 살아남고 강한 명세에서만 잡히는 변이체가 있어야 한다
        let only_strong: Vec<_> = weak
            .iter()
            .zip(&strong)
            .filter(|(w, s)| w.is_mutant && w.verdict.proved && s.verdict.refuted)
            .map(|(w, _)| w.implementation.clone())
            .collect();
        assert!(only_strong.len() >= 2, "{only_strong:?}");
        // 강한 명세는 모든 변이체를 잡는다
        assert!(strong[1..].iter().all(|r| r.verdict.refuted));
        // 기준선은 대부분 놓친다
        assert!(base.iter().filter(|r| r.is_mutant && r.verdict.proved).count() >= 5);
    }
}
