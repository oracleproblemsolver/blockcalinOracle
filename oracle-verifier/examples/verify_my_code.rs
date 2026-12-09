//! 실용성 예제: 내 구현을 검증기에 넣어 판정받기.
//!
//! 실행: cargo run --release --example verify_my_code
//!
//! 검증기의 각 층은 `verify(내 함수, 이름, 범위...)` 하나로 쓸 수 있다.
//! 실제로 쓰려면 아래의 예시 함수 자리에 Solidity·Rust 라이브러리의 구현을
//! 같은 꼴(fn 시그니처)로 옮겨 넣으면 된다.

use oracle_verifier::layers::{curve, exp_fixed, median, merkle, sorting};
use oracle_verifier::verdict::Verdict;

/// 예시 1: 가스를 아끼려고 항을 12개로 고정한 exp (WAD = 10^18)
fn my_exp(x: u128, s: u128) -> Option<u128> {
    let (mut term, mut sum) = (s, s);
    for k in 1..=12u128 {
        term = term.checked_mul(x)? / s / k;
        sum = sum.checked_add(term)?;
    }
    Some(sum)
}

/// 예시 2: 지분 가중 중앙값인데, 동점일 때 지분이 큰 쪽을 먼저 놓는다
fn my_median(r: &[(i64, u64)]) -> i64 {
    let mut v = r.to_vec();
    v.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
    let total: u64 = v.iter().map(|x| x.1).sum();
    let mut acc = 0;
    for (val, w) in v {
        acc += w;
        if 2 * acc >= total {
            return val;
        }
    }
    unreachable!()
}

/// 예시 3: 거래소 가격을 정렬하는 노드 코드 (NaN은 0으로 바꿔 넣는다)
fn my_sort(r: &[(f64, usize)]) -> Vec<(f64, usize)> {
    let mut v: Vec<_> = r.iter().map(|&(x, i)| (if x.is_nan() { 0.0 } else { x }, i)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v
}

fn show(layer: &str, v: &Verdict) {
    println!("[{}] {layer}\n    범위: {}", v.label(), v.scope);
    if let Some(c) = &v.counterexample {
        println!("    어디서: {}\n    왜: {}", c.r#where, c.why);
    }
}

fn main() {
    oracle_verifier::layers::sorting::quiet_panics();
    show("내 exp (12항)", &exp_fixed::verify(my_exp, "내 exp", 18, 32));
    show("내 가중 중앙값", &median::verify(my_median, "내 중앙값", 6));
    show("내 정렬 (NaN → 0)", &sorting::verify(my_sort, "내 정렬", 5, false));
    // 이미 들어 있는 정답 구현도 같은 방식으로 넣을 수 있다
    show("정답 점 덧셈", &curve::verify(curve::add_correct, "정답"));
    show("명세 그대로의 머클", &merkle::verify(merkle::spec_root, "명세", 64));
}
