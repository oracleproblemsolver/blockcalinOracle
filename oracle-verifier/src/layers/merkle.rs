//! 머클 루트: 잎 개수의 모든 크기에서 명세와 비교한다.
//!
//! 오라클이 체인 밖 자료를 한꺼번에 올릴 때, 자료 묶음은 머클 루트 하나로 요약된다.
//! 명세(비트코인 방식):
//!   - 잎이 1개면 루트는 그 잎이다.
//!   - 각 층에서 노드 수가 홀수면 마지막 노드를 복제해 짝을 맞춘다.
//!   - 부모 = SHA-256(왼쪽 ‖ 오른쪽)
//!
//! 칼럼 7장의 관찰: 2의 거듭제곱 개 잎만 쓰는 기준선 시험은 홀수 층이 생기지 않으므로
//! "홀수 복제 규칙"의 버그를 통째로 놓친다. 검증기는 1..=N개의 모든 크기를 돈다.

use sha2::{Digest, Sha256};

use crate::verdict::{FiveWOneH, Row, Verdict};

pub type Hash = [u8; 32];
pub type MerkleImpl = fn(&[Hash]) -> Hash;

fn h2(a: &Hash, b: &Hash) -> Hash {
    let mut s = Sha256::new();
    s.update(a);
    s.update(b);
    s.finalize().into()
}

/// 잎 i = SHA-256("leaf-" ‖ i). 서로 다른 잎을 결정적으로 만든다.
pub fn leaf(i: usize) -> Hash {
    Sha256::digest(format!("leaf-{i}").as_bytes()).into()
}

// ---------------------------------------------------------------------------
// 명세 (기준 구현). 검증기는 이 식과 값이 같은지를 본다.
// ---------------------------------------------------------------------------
pub fn spec_root(leaves: &[Hash]) -> Hash {
    let mut level = leaves.to_vec();
    while level.len() > 1 {
        if level.len() % 2 == 1 {
            level.push(*level.last().unwrap()); // 홀수면 마지막 복제
        }
        level = level.chunks(2).map(|p| h2(&p[0], &p[1])).collect();
    }
    level[0]
}

// ---------------------------------------------------------------------------
// 구현들 (판정 대상). 정답은 명세와 다른 방식(재귀)으로 썼다.
// ---------------------------------------------------------------------------

/// 정답: 재귀 버전. 명세와 코드 모양은 다르지만 같은 값을 내야 한다.
fn root_recursive(leaves: &[Hash]) -> Hash {
    if leaves.len() == 1 {
        return leaves[0];
    }
    let mut next = Vec::with_capacity(leaves.len() / 2 + 1);
    let mut i = 0;
    while i < leaves.len() {
        let l = &leaves[i];
        let r = leaves.get(i + 1).unwrap_or(l); // 짝이 없으면 자기 자신
        next.push(h2(l, r));
        i += 2;
    }
    root_recursive(&next)
}

/// 변이: 홀수 층에서 남는 노드를 복제하지 않고 그대로 위층으로 올린다.
fn root_promote_odd(leaves: &[Hash]) -> Hash {
    let mut level = leaves.to_vec();
    while level.len() > 1 {
        let mut next = vec![];
        for p in level.chunks(2) {
            next.push(if p.len() == 2 { h2(&p[0], &p[1]) } else { p[0] });
        }
        level = next;
    }
    level[0]
}

/// 변이: 홀수 층에서 마지막이 아니라 첫 노드를 복제한다.
fn root_dup_first(leaves: &[Hash]) -> Hash {
    let mut level = leaves.to_vec();
    while level.len() > 1 {
        if level.len() % 2 == 1 {
            level.push(level[0]);
        }
        level = level.chunks(2).map(|p| h2(&p[0], &p[1])).collect();
    }
    level[0]
}

/// 변이: 짝의 순서를 뒤집어 해시한다 (오른쪽 ‖ 왼쪽).
fn root_swapped(leaves: &[Hash]) -> Hash {
    let mut level = leaves.to_vec();
    while level.len() > 1 {
        if level.len() % 2 == 1 {
            level.push(*level.last().unwrap());
        }
        level = level.chunks(2).map(|p| h2(&p[1], &p[0])).collect();
    }
    level[0]
}

/// 변이: 잎이 하나일 때도 자기 자신과 해시한다 (H(leaf ‖ leaf)).
fn root_single_hashed(leaves: &[Hash]) -> Hash {
    if leaves.len() == 1 {
        return h2(&leaves[0], &leaves[0]);
    }
    spec_root(leaves)
}

pub const IMPLS: &[(&str, bool, MerkleImpl)] = &[
    ("정답: 재귀 구현", false, root_recursive),
    ("변이: 홀수 노드를 복제 없이 올림", true, root_promote_odd),
    ("변이: 첫 노드를 복제", true, root_dup_first),
    ("변이: 짝 순서 뒤집음", true, root_swapped),
    ("변이: 잎 1개도 해시", true, root_single_hashed),
];

fn hex8(h: &Hash) -> String {
    h.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>() + "…"
}

fn check_sizes(f: MerkleImpl, name: &str, sizes: &[usize], scope: &str) -> Verdict {
    for (i, &n) in sizes.iter().enumerate() {
        let leaves: Vec<Hash> = (0..n).map(leaf).collect();
        let (want, got) = (spec_root(&leaves), f(&leaves));
        if want != got {
            let cx = FiveWOneH {
                who: name.into(),
                what: "root(잎들) = 명세 루트 (홀수 층은 마지막 복제)".into(),
                when: format!("{}번째 크기 검사", i + 1),
                r#where: format!("잎 {n}개 (leaf-0 … leaf-{})", n - 1),
                why: format!("명세 {} ≠ 출력 {}", hex8(&want), hex8(&got)),
                how: format!("잎 leaf-0..leaf-{}로 루트를 다시 계산", n - 1),
            };
            return Verdict::refuted(scope, (i + 1) as u64, cx, vec![]);
        }
    }
    Verdict::proved(scope, sizes.len() as u64, vec!["값이 같은 것은 해시 바이트 32개의 정확한 비교".into()])
}

/// **공개 API**: 사용자의 머클 루트 구현 하나를 잎 1..=max_leaves개 모든 크기에서 판정한다.
pub fn verify(f: MerkleImpl, name: &str, max_leaves: usize) -> Verdict {
    let all: Vec<usize> = (1..=max_leaves.max(1)).collect();
    check_sizes(f, name, &all, &format!("잎 1~{}개의 모든 크기 (전수)", all.len()))
}

pub fn run(max_leaves: usize) -> (Vec<Row>, Vec<Row>) {
    let max_leaves = max_leaves.clamp(1, 256);
    let all: Vec<usize> = (1..=max_leaves).collect();
    let pow2: Vec<usize> = (1..).map(|k| 1usize << k).take_while(|&n| n <= max_leaves).collect();
    let vs = format!("잎 1~{max_leaves}개의 모든 크기 (전수)");
    let bs = format!("잎 2의 거듭제곱 개만 {:?} (기준선)", pow2);
    let ver = IMPLS.iter().map(|&(n, m, f)| Row::new(n, m, check_sizes(f, n, &all, &vs))).collect();
    let base = IMPLS.iter().map(|&(n, m, f)| Row::new(n, m, check_sizes(f, n, &pow2, &bs))).collect();
    (ver, base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts() {
        let (ver, base) = run(40);
        assert!(ver[0].verdict.proved);
        assert!(ver[1..].iter().all(|r| r.verdict.refuted));
        // 기준선은 홀수 규칙 버그를 놓친다
        let missed = base.iter().filter(|r| r.is_mutant && r.verdict.proved).count();
        assert!(missed >= 3, "기준선이 놓친 변이체 수: {missed}");
    }
}
