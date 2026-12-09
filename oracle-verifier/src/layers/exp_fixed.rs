//! 계산 층: 온체인 고정소수 exp를 나머지 사다리로 판정한다.
//!
//! 스마트 계약에는 부동소수가 없어서 e^x를 정수 고정소수(값 × SCALE)로 계산한다.
//! 구현은 유리수(정수) 계산이고, 비교 대상 e^x는 초월수다. 유리수와 초월수는
//! 등식으로 같아질 수 없으므로(칼럼 5장), 판정은 등식이 아니라 부등식 구간으로 한다.
//!
//! 나머지 사다리:
//!   S_n(x) = Σ_{k=0..n} x^k / k!   (정확한 유리수)
//!   0 ≤ e^x − S_n(x) ≤ x^{n+1}/(n+1)! · (n+2)/(n+1)    (0 ≤ x ≤ 1일 때)
//! 그래서 e^x는 [S_n, S_n + 나머지 상한] 안에 갇힌다. 이 구간과 구현의 출력을
//! 정확한 유리수로 비교하면, 부동소수 반올림 없이 판정이 끝난다.

use num_bigint::BigInt;
use num_rational::BigRational;
use num_integer::Integer;
use num_traits::One;

use crate::verdict::{FiveWOneH, Row, Verdict};

/// 고정소수 exp 구현의 꼴: (x × SCALE, SCALE) → e^x × SCALE (내림).
/// `None`은 온체인에서 오버플로로 트랜잭션이 되돌려진(revert) 경우다.
pub type ExpImpl = fn(u128, u128) -> Option<u128>;

// ---------------------------------------------------------------------------
// 구현들: 정답 하나 + 일부러 망가뜨린 변이체들
// ---------------------------------------------------------------------------

/// 정답 구현. 테일러 급수를 항이 0이 될 때까지 더한다.
/// term_k = term_{k-1} · x / SCALE / k  (매 단계 내림)
pub fn exp_correct(x: u128, s: u128) -> Option<u128> {
    let mut term = s; // x^0/0! = 1
    let mut sum = s;
    let mut k: u128 = 1;
    while term > 0 {
        term = term.checked_mul(x)? / s / k;
        sum = sum.checked_add(term)?;
        k += 1;
    }
    Some(sum)
}

/// 변이체: 계승으로 나누는 것을 잊었다 (x^k/k! 대신 x^k).
fn exp_no_factorial(x: u128, s: u128) -> Option<u128> {
    let mut term = s;
    let mut sum = s;
    for _ in 0..30 {
        term = term.checked_mul(x)? / s;
        sum = sum.checked_add(term)?;
    }
    Some(sum)
}

/// 변이체: 항을 5개(0~4차)에서 끊었다. 잘린 나머지가 허용치를 넘는다.
fn exp_few_terms(x: u128, s: u128) -> Option<u128> {
    let mut term = s;
    let mut sum = s;
    for k in 1..=4u128 {
        term = term.checked_mul(x)? / s / k;
        sum = sum.checked_add(term)?;
    }
    Some(sum)
}

/// 변이체: k 대신 k+1로 나눈다 (계승 인덱스가 하나 밀림).
fn exp_off_by_one(x: u128, s: u128) -> Option<u128> {
    let mut term = s;
    let mut sum = s;
    let mut k: u128 = 1;
    while term > 0 {
        term = term.checked_mul(x)? / s / (k + 1);
        sum = sum.checked_add(term)?;
        k += 1;
    }
    Some(sum)
}

/// 변이체: 곱하기 전에 먼저 나눴다 (term / SCALE * x). 정밀도를 통째로 잃는다.
fn exp_divide_first(x: u128, s: u128) -> Option<u128> {
    let mut term = s;
    let mut sum = s;
    let mut k: u128 = 1;
    while term > 0 && k < 64 {
        term = (term / s).checked_mul(x)? / k;
        sum = sum.checked_add(term)?;
        k += 1;
    }
    Some(sum)
}

/// 변이체: x = 1에서만 가스 절약용 상수표를 쓰는데, 그 상수에 오타가 있다.
/// 다른 모든 입력에서는 정답과 같아서, 무작위 시험으로는 거의 잡히지 않는다.
fn exp_typo_at_one(x: u128, s: u128) -> Option<u128> {
    if x == s {
        // "2.718281828459045235"를 "...045325"로 잘못 적은 것과 같은 효과(+90 ulp)
        return exp_correct(x, s).map(|v| v + 90);
    }
    exp_correct(x, s)
}

/// (이름, 변이체 여부, 함수)
pub const IMPLS: &[(&str, bool, ExpImpl)] = &[
    ("정답: 테일러 급수(항이 0이 될 때까지)", false, exp_correct),
    ("변이: 계승으로 안 나눔", true, exp_no_factorial),
    ("변이: 4차에서 끊음", true, exp_few_terms),
    ("변이: k 대신 k+1로 나눔", true, exp_off_by_one),
    ("변이: 곱하기 전에 나눔", true, exp_divide_first),
    ("변이: x=1 상수표 오타", true, exp_typo_at_one),
];

// ---------------------------------------------------------------------------
// 나머지 사다리: e^x를 양쪽에서 가두는 유리수 구간
// ---------------------------------------------------------------------------

/// x = p/q (0 ≤ x ≤ 1)에 대해 e^x ∈ [lo, hi]인 유리수 구간을 돌려준다.
///
/// 속도를 위해 분수를 매 항마다 약분하지 않고, 공통분모 D = q^n · n! 위의 정수로 쌓는다.
///   S_n = Σ_k p^k q^{n−k} · n!/k!  /  D
/// 각 항의 정수 계수 n!/k! 가 칼럼 1장의 조합론적 전역 상수와 같은 자리다.
pub fn exp_enclosure(p: &BigInt, q: &BigInt, n: u32) -> (BigRational, BigRational) {
    if *p == BigInt::from(0) {
        let one = BigRational::one(); // e^0 = 1, 구간 폭 0
        return (one.clone(), one);
    }
    // n!/k! 를 k = n에서 0으로 내려가며 곱해 만든다
    let mut num = BigInt::from(0);
    let mut fall = BigInt::from(1); // n!/k!
    let mut pk = p.pow(n); // p^k
    let mut qk = BigInt::from(1); // q^{n-k}
    for k in (0..=n).rev() {
        num += &pk * &qk * &fall;
        if k > 0 {
            fall *= k; // n!/(k−1)! = n!/k! · k
            pk /= p; // p^{k−1} (나누어떨어짐)
            qk *= q;
        }
    }
    let mut nfact = BigInt::from(1);
    for k in 2..=n {
        nfact *= k;
    }
    let den = q.pow(n) * &nfact;
    let lo = BigRational::new(num, den);
    // 꼬리 상한: x^{n+1}/(n+1)! · (n+2)/(n+1)   (0 ≤ x ≤ 1에서 등비급수로 묶음)
    let tail = BigRational::new(
        p.pow(n + 1) * BigInt::from(n + 2),
        q.pow(n + 1) * nfact * BigInt::from(n + 1) * BigInt::from(n + 1),
    );
    let hi = &lo + tail;
    (lo, hi)
}

/// 사다리를 몇 칸 내려갈지: 꼬리 1/(n+1)! 이 1 ulp보다 10^8배 이상 작아질 때까지.
/// (여기서 f64는 "몇 칸"을 고르는 데만 쓰고, 판정 자체에는 쓰지 않는다.
///  칸 수가 모자라면 구간이 넓어져 '미결'이 될 뿐 잘못된 판정이 나오지는 않는다.)
fn ladder_depth(scale_exp: u32) -> u32 {
    let target = 10f64.powi(-(scale_exp as i32) - 8);
    let mut f = 1f64;
    let mut n = 1u32;
    while f > target {
        n += 1;
        f /= n as f64;
    }
    n
}

/// 한 입력에 대한 판정. 반환: Ok(()) 증명, Err(이유) 반례, 그리고 미결 여부.
enum Point {
    Proved,
    Refuted(String),
    Undecided,
}

/// 효율성 1: e^x의 인증 구간은 구현과 무관하므로 입력마다 한 번만 계산해 모든 구현이 나눠 쓴다.
/// 효율성 2: 출력과 허용치는 정수(ulp)이므로, 구간 끝 lo·S, hi·S를 내림·올림한 정수만 있으면
///           비교가 **정확히** 정수 비교로 바뀐다 (정수 a에 대해 a ≥ r ⇔ a ≥ ⌈r⌉, a ≤ r ⇔ a ≤ ⌊r⌋).
///           근사가 아니라 같은 판정을 더 싸게 하는 것이다.
#[derive(Clone, Copy)]
pub struct Enclosure {
    lo_floor: i128, // ⌊lo·S⌋
    lo_ceil: i128,  // ⌈lo·S⌉
    hi_floor: i128, // ⌊hi·S⌋
    hi_ceil: i128,  // ⌈hi·S⌉
}

/// 효율성 3: 정확한 유리수 사다리는 SCALE 10^18에서 500자리짜리 정수를 만든다. 대신
/// 보호 자릿수 12개를 더한 고정소수로 사다리를 내려가되, 아래 끝은 매번 **내림**,
/// 위 끝은 매번 **올림**으로 계산한다(방향 반올림). 그러면 구간이 조금 넓어질 뿐
/// e^x를 가두는 성질은 그대로라서 판정은 여전히 엄밀하다.
/// (`fast_contains_exact` 시험이 정확한 사다리 구간을 언제나 감싸는지 확인한다.)
const GUARD: u32 = 12;

fn enclose(x: u128, s: u128, depth: u32) -> Enclosure {
    let g = BigInt::from(s) * BigInt::from(10u64).pow(GUARD); // 작업 배율 G = S · 10^12
    let (xb, sb) = (BigInt::from(x), BigInt::from(s));
    let div_floor = |a: &BigInt, b: &BigInt| a.div_floor(b);
    let div_ceil = |a: &BigInt, b: &BigInt| -((-a).div_floor(b));
    // 아래 끝: 모든 항을 내림
    let (mut t, mut lo) = (g.clone(), g.clone());
    for k in 1..=depth {
        t = div_floor(&(&t * &xb), &(&sb * k));
        lo += &t;
    }
    // 위 끝: 모든 항을 올림 + 꼬리 상한 x^{n+1}/(n+1)! · (n+2)/(n+1)
    let (mut t, mut hi) = (g.clone(), g.clone());
    for k in 1..=depth {
        t = div_ceil(&(&t * &xb), &(&sb * k));
        hi += &t;
    }
    let n1 = BigInt::from(depth + 1);
    let tail = div_ceil(&(&t * &xb * BigInt::from(depth + 2)), &(&sb * &n1 * &n1));
    hi += tail;
    // G 단위 → S 단위 (10^12로 나눔), 방향 맞춰 내림·올림
    let unit = BigInt::from(10u64).pow(GUARD);
    let i = |v: BigInt| -> i128 { v.try_into().expect("e^x·S는 i128 범위 안") };
    Enclosure {
        lo_floor: i(div_floor(&lo, &unit)),
        lo_ceil: i(div_ceil(&lo, &unit)),
        hi_floor: i(div_floor(&hi, &unit)),
        hi_ceil: i(div_ceil(&hi, &unit)),
    }
}

/// 정확한 유리수 사다리로 만든 구간 (느리지만 폭이 가장 좁다). 빠른 구간이 '미결'을 낸 점에서만 쓴다.
fn enclose_exact(x: u128, s: u128, depth: u32) -> Enclosure {
    let (lo, hi) = exp_enclosure(&BigInt::from(x), &BigInt::from(s), depth);
    let sr = BigRational::from_integer(BigInt::from(s));
    let (los, his) = (lo * &sr, hi * &sr);
    let i = |r: BigRational| -> i128 { r.to_integer().try_into().expect("e^x·S는 i128 범위 안") };
    Enclosure { lo_floor: i(los.floor()), lo_ceil: i(los.ceil()), hi_floor: i(his.floor()), hi_ceil: i(his.ceil()) }
}

fn enclose_all(inputs: &[u128], s: u128, depth: u32) -> Vec<Enclosure> {
    // 입력을 코어 수만큼 나눠 동시에 계산
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let chunk = inputs.len().div_ceil(threads).max(1);
    std::thread::scope(|sc| {
        let hs: Vec<_> = inputs
            .chunks(chunk)
            .map(|part| sc.spawn(move || part.iter().map(|&x| enclose(x, s, depth)).collect::<Vec<_>>()))
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn judge_point(f: ExpImpl, x: u128, s: u128, tol_ulp: u128, e: &Enclosure) -> Point {
    let out = match f(x, s) {
        Some(v) => v as i128,
        None => return Point::Refuted("오버플로로 트랜잭션이 되돌려짐(revert)".into()),
    };
    let tol = tol_ulp as i128;
    // 증명: out − hi·S ≥ −tol  그리고  out − lo·S ≤ tol
    if out + tol >= e.hi_ceil && out - tol <= e.lo_floor {
        Point::Proved
    // 반례: out − lo·S < −tol (너무 작음)  또는  out − hi·S > tol (너무 큼)
    } else if out + tol < e.lo_ceil || out - tol > e.hi_floor {
        // 정수로 적은 보수적 크기: 실제 오차는 이 값보다 크다
        let ulps = if out - tol > e.hi_floor { out - e.hi_ceil } else { e.lo_floor - out };
        Point::Refuted(format!(
            "출력 {out}의 오차가 허용 {tol_ulp} ulp를 넘음 (e^x의 인증 구간에서 {ulps} ulp 넘게 떨어짐)"
        ))
    } else {
        Point::Undecided // 오차 구간이 허용치를 걸침 — 사다리를 더 내려야 함
    }
}

// ---------------------------------------------------------------------------
// 입력 집합: 검증기(모든 입력 또는 경계+거듭제곱+표본) vs 기준선(무작위 100개)
// ---------------------------------------------------------------------------

/// 결정적 의사난수(선형 합동). 같은 씨앗이면 같은 입력이 나와 재현할 수 있다.
fn lcg_inputs(seed: u64, count: usize, s: u128) -> Vec<u128> {
    let mut st = seed;
    (0..count)
        .map(|_| {
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let hi = (st >> 11) as u128;
            st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let lo = (st >> 11) as u128;
            ((hi << 53) | lo) % (s + 1)
        })
        .collect()
}

/// 검증기가 보는 입력. SCALE이 작으면 0..=SCALE 전부(전수), 크면 경계·거듭제곱·표본.
fn verifier_inputs(s: u128) -> (Vec<u128>, String) {
    if s <= 100_000 {
        ((0..=s).collect(), format!("x ∈ [0, 1]의 모든 고정소수 입력 {}개 (전수)", s + 1))
    } else {
        let mut v = vec![0, 1, 2, s / 2, s - 1, s];
        let mut p = 1u128;
        while p <= s {
            v.push(p);
            p <<= 1;
        }
        v.extend(lcg_inputs(42, 2000, s));
        v.sort_unstable();
        v.dedup();
        let n = v.len();
        (v, format!("경계값·2의 거듭제곱·결정적 표본 {n}개 (전수 아님: 이 입력들에서만의 결론)"))
    }
}

#[allow(clippy::too_many_arguments)]
fn run_on(f: ExpImpl, name: &str, inputs: &[u128], encs: &[Enclosure], s: u128, tol: u128, depth: u32, scope: &str) -> Verdict {
    let mut undecided = 0u64;
    for (i, &x) in inputs.iter().enumerate() {
        // 빠른 구간으로 먼저 판정하고, '미결'이면 그 점만 정확한 사다리로 다시 판정한다
        let mut point = judge_point(f, x, s, tol, &encs[i]);
        if matches!(point, Point::Undecided) {
            point = judge_point(f, x, s, tol, &enclose_exact(x, s, depth));
        }
        match point {
            Point::Proved => {}
            Point::Undecided => undecided += 1,
            Point::Refuted(why) => {
                let cx = FiveWOneH {
                    who: name.to_string(),
                    what: format!("|exp(x)·SCALE의 출력 − e^x·SCALE| ≤ {tol} ulp"),
                    when: format!("{}번째 입력 (전체 {}개 중)", i + 1, inputs.len()),
                    r#where: format!("x = {x}/{s} = {}", fmt_ratio(x, s)),
                    why,
                    how: format!("exp({x}, {s})를 다시 호출하면 같은 값이 나온다 (결정적)"),
                };
                return Verdict::refuted(scope, (i + 1) as u64, cx, vec![]);
            }
        }
    }
    let notes = vec![
        format!("기준: 나머지 사다리 S_{depth}(x) ≤ e^x ≤ S_{depth}(x) + x^{}/{}!·{}/{}", depth + 1, depth + 1, depth + 2, depth + 1),
        "모든 비교는 정확한 유리수 산술 (부동소수 반올림 없음)".into(),
    ];
    if undecided > 0 {
        Verdict::undecided(scope, inputs.len() as u64, notes)
    } else {
        Verdict::proved(scope, inputs.len() as u64, notes)
    }
}

fn fmt_ratio(x: u128, s: u128) -> String {
    let r = BigRational::new(BigInt::from(x), BigInt::from(s));
    if r.is_integer() {
        r.to_integer().to_string()
    } else {
        // 사람이 읽기 위한 근사 표시일 뿐, 판정에는 쓰지 않는다
        format!("≈ {:.6}", x as f64 / s as f64)
    }
}

/// **공개 API**: 사용자의 고정소수 exp 구현 하나를 판정한다.
///
/// ```ignore
/// let v = exp_fixed::verify(my_exp, "내 exp", 18, 32);
/// assert!(v.proved);
/// ```
pub fn verify(f: ExpImpl, name: &str, scale_exp: u32, tol_ulp: u128) -> Verdict {
    let s = 10u128.pow(scale_exp);
    let (inputs, scope) = verifier_inputs(s);
    let depth = ladder_depth(scale_exp);
    let encs = enclose_all(&inputs, s, depth);
    run_on(f, name, &inputs, &encs, s, tol_ulp, depth, &scope)
}

/// 모든 구현을 검증기와 기준선으로 돌린다.
pub fn run(scale_exp: u32, tol_ulp: u128) -> (Vec<Row>, Vec<Row>) {
    let s = 10u128.pow(scale_exp);
    let depth = ladder_depth(scale_exp);
    let (vin, vscope) = verifier_inputs(s);
    let bin = lcg_inputs(7, 100, s);
    let bscope = "무작위 입력 100개 (기준선)";
    // 구간은 입력마다 한 번만 계산하고, 구현들은 동시에 판정한다
    let venc = enclose_all(&vin, s, depth);
    let benc = enclose_all(&bin, s, depth);
    let results: Vec<(Row, Row)> = std::thread::scope(|sc| {
        let hs: Vec<_> = IMPLS
            .iter()
            .map(|&(name, mutant, f)| {
                let (vin, bin, venc, benc, vscope) = (&vin, &bin, &venc, &benc, &vscope);
                sc.spawn(move || {
                    (
                        Row::new(name, mutant, run_on(f, name, vin, venc, s, tol_ulp, depth, vscope)),
                        Row::new(name, mutant, run_on(f, name, bin, benc, s, tol_ulp, depth, bscope)),
                    )
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let (ver, base): (Vec<Row>, Vec<Row>) = results.into_iter().unzip();
    (ver, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enclosure_contains_e() {
        // e ∈ [2.718281828459045, 2.718281828459046]
        let (lo, hi) = exp_enclosure(&BigInt::from(1), &BigInt::from(1), 20);
        let a = BigRational::new(BigInt::from(2718281828459045u64), BigInt::from(10u64.pow(15)));
        let b = BigRational::new(BigInt::from(2718281828459046u64), BigInt::from(10u64.pow(15)));
        assert!(a < lo && hi < b);
    }

    #[test]
    fn fast_contains_exact() {
        // 방향 반올림 구간이 정확한 유리수 사다리 구간을 언제나 감싸는가
        for scale in [4u32, 9, 18] {
            let s = 10u128.pow(scale);
            let depth = ladder_depth(scale);
            for x in [0, 1, 2, s / 3, s / 2, s - 1, s] {
                let f = enclose(x, s, depth);
                let (lo, hi) = exp_enclosure(&BigInt::from(x), &BigInt::from(s), depth);
                let sr = BigRational::from_integer(BigInt::from(s));
                assert!(BigRational::from_integer(f.lo_floor.into()) <= lo * &sr, "아래 끝 x={x}");
                assert!(BigRational::from_integer(f.hi_ceil.into()) >= hi * &sr, "위 끝 x={x}");
            }
        }
    }

    #[test]
    fn correct_is_proved_and_mutants_refuted() {
        for scale in [4u32, 18] {
            let (rows, _) = run(scale, 32);
            assert!(rows[0].verdict.proved, "정답 구현은 증명되어야 한다 (scale 10^{scale})");
            for r in &rows[1..] {
                assert!(r.verdict.refuted, "{}는 반례가 나와야 한다 (scale 10^{scale})", r.implementation);
            }
        }
    }
}

#[cfg(test)]
mod bench {
    use super::*;
    use std::time::Instant;

    /// cargo test --release bench_reference -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_reference() {
        let s = 10u128.pow(18);
        let depth = ladder_depth(18);
        let (inputs, _) = verifier_inputs(s);
        let n = inputs.len();

        // A. 흔한 방식: f64로 기준값을 만들고 허용치와 비교
        let t = Instant::now();
        let mut false_alarm = 0;
        for &x in &inputs {
            let reference = (x as f64 / s as f64).exp() * s as f64;
            let out = exp_correct(x, s).unwrap() as f64;
            if (out - reference).abs() > 32.0 {
                false_alarm += 1;
            }
        }
        let a = t.elapsed();

        // B. 정확한 유리수 사다리 (첫 버전)
        let t = Instant::now();
        for &x in &inputs {
            std::hint::black_box(enclose_exact(x, s, depth));
        }
        let b = t.elapsed();

        // C. 방향 반올림 사다리 (지금 버전)
        let t = Instant::now();
        for &x in &inputs {
            std::hint::black_box(enclose(x, s, depth));
        }
        let c = t.elapsed();

        println!("입력 {n}개, 단일 스레드, SCALE 10^18, 허용 32 ulp");
        println!("A f64 기준값      : {:>10.3} ms  ({:.2} µs/입력)  정답 구현을 반례로 오판: {false_alarm}개", a.as_secs_f64() * 1e3, a.as_secs_f64() * 1e6 / n as f64);
        println!("B 정확 유리수     : {:>10.3} ms  ({:.2} µs/입력)", b.as_secs_f64() * 1e3, b.as_secs_f64() * 1e6 / n as f64);
        println!("C 방향 반올림     : {:>10.3} ms  ({:.2} µs/입력)", c.as_secs_f64() * 1e3, c.as_secs_f64() * 1e6 / n as f64);
        println!("f64 한 ulp 크기 at e·10^18 ≈ {:.0} 고정소수 ulp", f64::EPSILON * 2.718281828 * 1e18);
    }
}
