//! 작은 소수체 위의 타원곡선: 점 덧셈을 "같음 술어의 층"마다 전수로 판정한다.
//!
//! secp256k1은 y² = x³ + 7 (mod p, p는 256비트 소수)이다. 같은 꼴의 곡선을 작은 소수
//! p = 73 위에 만들면 점이 64개뿐이라, 모든 점의 모든 쌍·모든 세 쌍을 빠짐없이 돌 수 있다.
//! 덧셈 공식의 코드 경로는 p의 크기와 상관없이 같으므로, 경로 버그는 여기서 그대로 드러난다.
//!
//! 칼럼 7장: "secp256k1 점 덧셈은 같음 술어의 층 7가지마다 증명되었고, 일반 위치의
//! 무작위 덧셈 한 번인 기준선은 두 배·역원·자기사상 쌍 층의 버그 54개를 놓쳤다."
//!
//! 덧셈 코드는 "x₁ = x₂인가, y₁ = y₂인가, 무한원점인가" 같은 같음 비교로 갈라진다.
//! 그 비교가 만드는 층:
//!   ∞+∞ · ∞+Q · P+∞ · 두 배(P=Q, y≠0) · 2-꼬임 두 배(P=Q, y=0) · 역원(P=−Q)
//!   · 자기사상 쌍(x는 다르고 y가 같음: Q = φ(P), φ(x,y) = (βx, y), β³ = 1)
//!   · 일반 위치
//! 무작위 쌍은 거의 언제나 "일반 위치"에 떨어지므로 나머지 층의 버그를 못 본다.
//!
//! 명세는 구현과 독립인 **군 공리**다: 닫힘(결과가 곡선 위), 항등원, 역원, 교환, 결합.
//! 정답 구현을 기준으로 삼지 않으므로 "정답이 틀렸을 가능성"도 같이 걸러진다.

use serde::Serialize;

use crate::verdict::{FiveWOneH, Row, Verdict};

pub const P: i64 = 73; // p ≡ 1 (mod 3): 자기사상 β가 있고, x³ = −7에 해가 있어 2-꼬임 점도 있다
const B: i64 = 7;

/// 점: None = 무한원점(항등원)
pub type Pt = Option<(i64, i64)>;
/// 덧셈 구현: 결과가 None(=Err)이면 0으로 나누기 같은 실행 실패
pub type AddImpl = fn(Pt, Pt) -> Result<Pt, &'static str>;

fn m(a: i64) -> i64 {
    a.rem_euclid(P)
}

/// 모듈러 역원. 0이면 실패 (온체인/라이브러리에서는 패닉이나 잘못된 값)
fn inv(a: i64) -> Result<i64, &'static str> {
    let a = m(a);
    if a == 0 {
        return Err("0의 역원을 구하려 함 (0으로 나누기)");
    }
    // 페르마: a^(p−2)
    let (mut r, mut b, mut e) = (1i64, a, P - 2);
    while e > 0 {
        if e & 1 == 1 {
            r = r * b % P;
        }
        b = b * b % P;
        e >>= 1;
    }
    Ok(r)
}

pub fn on_curve(p: Pt) -> bool {
    match p {
        None => true,
        Some((x, y)) => m(y * y) == m(x * x * x + B),
    }
}

pub fn all_points() -> Vec<Pt> {
    let mut v = vec![None];
    for x in 0..P {
        for y in 0..P {
            if on_curve(Some((x, y))) {
                v.push(Some((x, y)));
            }
        }
    }
    v
}

fn neg(p: Pt) -> Pt {
    p.map(|(x, y)| (x, m(-y)))
}

fn chord(x1: i64, y1: i64, x2: i64, y2: i64) -> Result<Pt, &'static str> {
    let l = m((y2 - y1) * inv(x2 - x1)?);
    let x3 = m(l * l - x1 - x2);
    Ok(Some((x3, m(l * (x1 - x3) - y1))))
}

fn tangent(x: i64, y: i64) -> Result<Pt, &'static str> {
    let l = m(3 * x * x * inv(2 * y)?);
    let x3 = m(l * l - 2 * x);
    Ok(Some((x3, m(l * (x - x3) - y))))
}

// ---------------------------------------------------------------------------
// 구현들
// ---------------------------------------------------------------------------

/// 정답: 모든 경우를 나눈다.
pub fn add_correct(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    match (p, q) {
        (None, _) => Ok(q),
        (_, None) => Ok(p),
        (Some((x1, y1)), Some((x2, y2))) => {
            if x1 == x2 {
                if m(y1 + y2) == 0 {
                    Ok(None) // P = −Q (y = 0인 2-꼬임 점의 두 배도 여기)
                } else {
                    tangent(x1, y1) // P = Q
                }
            } else {
                chord(x1, y1, x2, y2)
            }
        }
    }
}

/// 변이: "같은 점인가"를 y만 보고 판단한다. 자기사상 쌍(x는 다르고 y가 같음)을 두 배로 처리한다.
fn add_y_only(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    match (p, q) {
        (None, _) => Ok(q),
        (_, None) => Ok(p),
        (Some((x1, y1)), Some((x2, y2))) => {
            if y1 == y2 && y1 != 0 {
                tangent(x1, y1)
            } else if x1 == x2 {
                Ok(None)
            } else {
                chord(x1, y1, x2, y2)
            }
        }
    }
}

/// 변이: 두 배 경우가 없다. 언제나 할선 공식 → x₁ = x₂에서 0으로 나누기.
fn add_no_doubling(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    match (p, q) {
        (None, _) => Ok(q),
        (_, None) => Ok(p),
        (Some((x1, y1)), Some((x2, y2))) => chord(x1, y1, x2, y2),
    }
}

/// 변이: x₁ = x₂이면 무조건 두 배로 본다. P + (−P)가 ∞가 아니라 2P가 된다.
fn add_no_inverse(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    match (p, q) {
        (None, _) => Ok(q),
        (_, None) => Ok(p),
        (Some((x1, y1)), Some((x2, y2))) => {
            if x1 == x2 {
                tangent(x1, y1)
            } else {
                chord(x1, y1, x2, y2)
            }
        }
    }
}

/// 변이: x가 같을 때 y가 같으면 무조건 접선 공식을 쓴다. y = 0인 2-꼬임 점(P = −P)에서 2y = 0으로 나눈다.
fn add_no_two_torsion(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    match (p, q) {
        (None, _) => Ok(q),
        (_, None) => Ok(p),
        (Some((x1, y1)), Some((x2, y2))) => {
            if x1 == x2 {
                if y1 != y2 { Ok(None) } else { tangent(x1, y1) }
            } else {
                chord(x1, y1, x2, y2)
            }
        }
    }
}

/// 변이: 무한원점을 (0, 0)이라는 보통 좌표로 저장한다 (흔한 직렬화 실수).
fn add_infinity_as_zero(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    let (x1, y1) = p.unwrap_or((0, 0));
    let (x2, y2) = q.unwrap_or((0, 0));
    if x1 == x2 {
        if m(y1 + y2) == 0 { Ok(None) } else { tangent(x1, y1) }
    } else {
        chord(x1, y1, x2, y2)
    }
}

/// 변이: 결과 y의 부호를 뒤집었다 (−(P+Q)를 돌려줌). 곡선 위에는 있어서 닫힘은 통과한다.
fn add_sign_flip(p: Pt, q: Pt) -> Result<Pt, &'static str> {
    add_correct(p, q).map(|r| if p.is_some() && q.is_some() { neg(r) } else { r })
}

pub const IMPLS: &[(&str, bool, AddImpl)] = &[
    ("정답: 모든 경우 분기", false, add_correct),
    ("변이: 같은 점을 y로만 판단", true, add_y_only),
    ("변이: 두 배 경우 없음", true, add_no_doubling),
    ("변이: x가 같으면 무조건 두 배", true, add_no_inverse),
    ("변이: 2-꼬임 점 미처리", true, add_no_two_torsion),
    ("변이: 무한원점을 (0,0)으로", true, add_infinity_as_zero),
    ("변이: 결과 부호 뒤집힘", true, add_sign_flip),
];

// ---------------------------------------------------------------------------
// 같음 술어의 층
// ---------------------------------------------------------------------------

pub const LAYERS: [&str; 8] = [
    "∞ + ∞",
    "∞ + Q",
    "P + ∞",
    "두 배 (P = Q, y ≠ 0)",
    "2-꼬임 두 배 (P = Q, y = 0)",
    "역원 (P = −Q, y ≠ 0)",
    "자기사상 쌍 (x ≠, y =)",
    "일반 위치",
];

pub fn layer(p: Pt, q: Pt) -> usize {
    match (p, q) {
        (None, None) => 0,
        (None, _) => 1,
        (_, None) => 2,
        (Some((x1, y1)), Some((x2, y2))) => {
            if x1 == x2 && y1 == y2 {
                if y1 == 0 { 4 } else { 3 }
            } else if x1 == x2 {
                5
            } else if y1 == y2 {
                6
            } else {
                7
            }
        }
    }
}

fn fmt(p: Pt) -> String {
    match p {
        None => "∞".into(),
        Some((x, y)) => format!("({x}, {y})"),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LayerRow {
    pub implementation: String,
    pub is_mutant: bool,
    /// 층마다 (그 층의 쌍 수, 그 층에서 결과가 정답 구현과 다른 쌍 수)
    /// 판정은 공리로 하고, 이 표는 원인이 어느 층에 있는지 짚는 **보조**다 (칼럼 6장:
    /// "미분·선형화·고유값은 원인을 찾는 보조로만 쓴다"와 같은 자리).
    pub layers: Vec<(u64, u64)>,
}

/// 한 쌍 (P, Q)에 대한 공리 검사. 결합 법칙은 모든 R에 대해.
fn check_pair(f: AddImpl, pts: &[Pt], p: Pt, q: Pt) -> Result<(), (String, String)> {
    let pq = f(p, q).map_err(|e| ("실행 실패".to_string(), e.to_string()))?;
    if !on_curve(pq) {
        return Err(("닫힘: P + Q는 곡선 위에 있어야 함".into(), format!("결과 {}가 곡선 밖", fmt(pq))));
    }
    let qp = f(q, p).map_err(|e| ("실행 실패".to_string(), e.to_string()))?;
    if pq != qp {
        return Err(("교환: P + Q = Q + P".into(), format!("{} ≠ {}", fmt(pq), fmt(qp))));
    }
    if q.is_none() && pq != p {
        return Err(("항등원: P + ∞ = P".into(), format!("결과 {}", fmt(pq))));
    }
    if q == neg(p) && pq.is_some() {
        return Err(("역원: P + (−P) = ∞".into(), format!("결과 {}", fmt(pq))));
    }
    for &r in pts {
        let left = f(pq, r).map_err(|e| ("실행 실패".to_string(), format!("(P+Q)+R, R = {}: {e}", fmt(r))))?;
        let qr = f(q, r).map_err(|e| ("실행 실패".to_string(), format!("Q+R, R = {}: {e}", fmt(r))))?;
        let right = f(p, qr).map_err(|e| ("실행 실패".to_string(), format!("P+(Q+R), R = {}: {e}", fmt(r))))?;
        if left != right {
            return Err((
                "결합: (P + Q) + R = P + (Q + R)".into(),
                format!("R = {}에서 {} ≠ {}", fmt(r), fmt(left), fmt(right)),
            ));
        }
    }
    Ok(())
}

fn exhaustive(f: AddImpl, name: &str, pts: &[Pt]) -> (Verdict, Vec<(u64, u64)>) {
    let mut per_layer = vec![(0u64, 0u64); LAYERS.len()];
    let mut first: Option<FiveWOneH> = None;
    let mut cases = 0u64;
    for &p in pts {
        for &q in pts {
            cases += 1;
            let l = layer(p, q);
            per_layer[l].0 += 1;
            // 국소화(보조): 이 쌍의 결과가 정답 구현과 다른가
            if f(p, q) != add_correct(p, q) {
                per_layer[l].1 += 1;
            }
            // 판정(본체): 군 공리. 첫 반례를 찾은 뒤에는 비싼 결합 검사(R 전부)를 건너뛴다
            if first.is_none()
                && let Err((what, why)) = check_pair(f, pts, p, q)
            {
                first = Some(FiveWOneH {
                    who: name.into(),
                    what,
                    when: format!("{cases}번째 쌍 · 층: {}", LAYERS[l]),
                    r#where: format!("P = {}, Q = {}", fmt(p), fmt(q)),
                    why,
                    how: format!("y² = x³ + 7 (mod {P}) 위에서 add(P, Q)를 다시 계산"),
                });
            }
        }
    }
    let scope = format!(
        "y² = x³ + 7 (mod {P})의 점 {}개: 모든 쌍 {}개 × 결합 법칙용 R 전부 (전수, 층 8개)",
        pts.len(),
        pts.len() * pts.len()
    );
    let v = match first {
        Some(cx) => {
            let bad: Vec<String> = per_layer
                .iter()
                .enumerate()
                .filter(|(_, c)| c.1 > 0)
                .map(|(i, c)| format!("{} {}/{}", LAYERS[i], c.1, c.0))
                .collect();
            Verdict::refuted(scope, cases, cx, vec![format!("결과가 틀린 층 (국소화): {}", bad.join(" · "))])
        }
        None => Verdict::proved(scope, cases, vec!["8개 층 모두에서 닫힘·항등원·역원·교환·결합 성립".into()]),
    };
    (v, per_layer)
}

/// 기준선: 일반 위치의 무작위 쌍 100개에서 닫힘과 교환만 본다 (흔한 단위 테스트).
fn baseline(f: AddImpl, name: &str, pts: &[Pt]) -> Verdict {
    let affine: Vec<Pt> = pts.iter().copied().filter(|p| p.is_some()).collect();
    let mut st: u64 = 12345;
    let mut cases = 0u64;
    while cases < 100 {
        st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let p = affine[(st >> 33) as usize % affine.len()];
        st = st.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let q = affine[(st >> 33) as usize % affine.len()];
        if layer(p, q) != 7 {
            continue; // 일반 위치만
        }
        cases += 1;
        let bad = match (f(p, q), f(q, p)) {
            (Ok(a), Ok(b)) => (!on_curve(a) || a != b).then(|| format!("결과 {} / {}", fmt(a), fmt(b))),
            (Err(e), _) | (_, Err(e)) => Some(e.to_string()),
        };
        if let Some(why) = bad {
            let cx = FiveWOneH {
                who: name.into(),
                what: "닫힘·교환 (일반 위치 무작위 쌍)".into(),
                when: format!("{cases}번째 무작위 쌍"),
                r#where: format!("P = {}, Q = {}", fmt(p), fmt(q)),
                why,
                how: "같은 씨앗으로 다시 뽑으면 같은 쌍".into(),
            };
            return Verdict::refuted("일반 위치 무작위 쌍 100개 (기준선)", cases, cx, vec![]);
        }
    }
    Verdict::proved("일반 위치 무작위 쌍 100개 (기준선)", cases, vec![])
}

/// **공개 API**: 사용자의 점 덧셈 구현 하나를 층 8개 전수로 판정한다.
pub fn verify(f: AddImpl, name: &str) -> Verdict {
    exhaustive(f, name, &all_points()).0
}

pub fn run() -> (Vec<Row>, Vec<Row>, Vec<LayerRow>) {
    let pts = all_points();
    let mut ver = vec![];
    let mut base = vec![];
    let mut layers = vec![];
    for &(name, mutant, f) in IMPLS {
        let (v, per) = exhaustive(f, name, &pts);
        ver.push(Row::new(name, mutant, v));
        base.push(Row::new(name, mutant, baseline(f, name, &pts)));
        layers.push(LayerRow { implementation: name.into(), is_mutant: mutant, layers: per });
    }
    (ver, base, layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_has_every_layer() {
        let pts = all_points();
        assert_eq!(pts.len(), 64);
        let mut seen = [false; 8];
        for &p in &pts {
            for &q in &pts {
                seen[layer(p, q)] = true;
            }
        }
        assert!(seen.iter().all(|&s| s), "8개 층이 모두 나타나야 한다");
    }

    #[test]
    fn verdicts() {
        let (ver, base, _) = run();
        assert!(ver[0].verdict.proved);
        assert!(ver[1..].iter().all(|r| r.verdict.refuted));
        let missed = base.iter().filter(|r| r.is_mutant && r.verdict.proved).count();
        assert!(missed >= 4, "기준선이 놓친 변이체: {missed}");
    }
}
