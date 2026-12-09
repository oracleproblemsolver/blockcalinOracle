//! 머클 명세 자체의 판정: 서로 다른 자료 목록이 같은 루트를 내는가 (단사성).
//!
//! `merkle.rs`는 "구현이 명세와 같은가"를 본다. 여기서는 한 단계 위로 올라가
//! "명세가 약속을 지키는가"를 본다. 머클 루트의 약속은 이것이다.
//!
//!   서로 다른 자료 목록  ⇒  서로 다른 루트
//!
//! 칼럼 프롤로그와 4장 전제 4: "x ∨ True처럼 한 번 참으로 접힌 값은 자기가 어디서
//! 왔는지를 잃는다." 해시 자체는 (실용적으로) 접히지 않지만, 트리를 만드는 **규칙**이
//! 서로 다른 입력을 같은 모양으로 접어 버리면 해시가 아무리 강해도 소용이 없다.
//! 그 접힘을 작은 범위 전수 탐색으로 찾는다.
//!
//! 실제 사례 (비트코인):
//! - CVE-2012-2459: 홀수 층의 마지막 노드 복제 때문에 [a,b,c]와 [a,b,c,c]가 같은 루트
//! - CVE-2017-12842: 잎과 내부 노드를 구별하지 않아서, 64바이트 자료 하나가
//!   내부 노드(두 해시의 이어 붙임)로 읽힐 수 있음
//!
//! 비교하는 명세 셋
//! - 비트코인: 잎 = H(자료), 홀수면 마지막 복제, 부모 = H(왼 ‖ 오)
//! - 홀수 승격: 잎 = H(자료), 홀수면 남는 노드를 그대로 위로, 부모 = H(왼 ‖ 오)
//! - RFC 6962 (Certificate Transparency): 잎 = H(0x00 ‖ 자료), 부모 = H(0x01 ‖ 왼 ‖ 오),
//!   2의 거듭제곱 경계로 쪼갬 (복제 없음)

use std::collections::HashMap;

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::verdict::{FiveWOneH, Verdict};

type Hash = [u8; 32];
type Data = Vec<u8>;
type SpecFn = fn(&[Data]) -> Hash;
type LeafFn = fn(&[u8]) -> Hash;

fn sha(parts: &[&[u8]]) -> Hash {
    let mut s = Sha256::new();
    for p in parts {
        s.update(p);
    }
    s.finalize().into()
}

// ---------------------------------------------------------------------------
// 세 명세
// ---------------------------------------------------------------------------

fn bitcoin_leaf(d: &[u8]) -> Hash {
    sha(&[d])
}

fn bitcoin(items: &[Data]) -> Hash {
    let mut level: Vec<Hash> = items.iter().map(|d| bitcoin_leaf(d)).collect();
    while level.len() > 1 {
        if level.len() % 2 == 1 {
            level.push(*level.last().unwrap());
        }
        level = level.chunks(2).map(|p| sha(&[&p[0], &p[1]])).collect();
    }
    level[0]
}

fn promote_odd(items: &[Data]) -> Hash {
    let mut level: Vec<Hash> = items.iter().map(|d| bitcoin_leaf(d)).collect();
    while level.len() > 1 {
        level = level
            .chunks(2)
            .map(|p| if p.len() == 2 { sha(&[&p[0], &p[1]]) } else { p[0] })
            .collect();
    }
    level[0]
}

fn rfc6962_leaf(d: &[u8]) -> Hash {
    sha(&[&[0x00], d])
}

fn rfc6962(items: &[Data]) -> Hash {
    if items.len() == 1 {
        return rfc6962_leaf(&items[0]);
    }
    // k = n보다 작은 가장 큰 2의 거듭제곱
    let k = 1usize << (usize::BITS - 1 - (items.len() - 1).leading_zeros());
    let (l, r) = (rfc6962(&items[..k]), rfc6962(&items[k..]));
    sha(&[&[0x01], &l, &r])
}

/// (이름, 명세, 잎 해시) — 잎 해시는 64바이트 들어올림에 쓴다
const SPECS: &[(&str, SpecFn, LeafFn)] = &[
    ("비트코인 (마지막 복제, 접두 없음)", bitcoin, bitcoin_leaf),
    ("홀수 승격 (복제 없음, 접두 없음)", promote_odd, bitcoin_leaf),
    ("RFC 6962 (잎 0x00 · 노드 0x01 접두)", rfc6962, rfc6962_leaf),
];

// ---------------------------------------------------------------------------
// 탐색
// ---------------------------------------------------------------------------

const ALPHABET: [&str; 4] = ["a", "b", "c", "d"];

/// 길이 1..=max_len의 모든 목록 (짧은 것부터 → 처음 찾은 충돌이 최소 반례)
fn all_lists(max_len: usize) -> Vec<Vec<usize>> {
    let mut out = vec![];
    for len in 1..=max_len {
        for code in 0..ALPHABET.len().pow(len as u32) {
            out.push((0..len).map(|i| code / ALPHABET.len().pow(i as u32) % ALPHABET.len()).collect());
        }
    }
    out
}

fn to_data(list: &[usize]) -> Vec<Data> {
    list.iter().map(|&i| ALPHABET[i].as_bytes().to_vec()).collect()
}

fn show(list: &[usize]) -> String {
    format!("[{}]", list.iter().map(|&i| ALPHABET[i]).collect::<Vec<_>>().join(", "))
}

fn hex8(h: &Hash) -> String {
    h.iter().take(6).map(|b| format!("{b:02x}")).collect::<String>() + "…"
}

/// 탐색 1: 짧은 자료 목록끼리 루트가 겹치는가 (복제 규칙의 접힘)
fn search_duplicates(name: &str, spec: SpecFn, max_len: usize) -> Verdict {
    let scope = format!("자료 4종 {{a,b,c,d}}로 만든 길이 1~{max_len}의 모든 목록");
    let mut seen: HashMap<Hash, Vec<usize>> = HashMap::new();
    let lists = all_lists(max_len);
    for (i, l) in lists.iter().enumerate() {
        let root = spec(&to_data(l));
        if let Some(prev) = seen.get(&root) {
            let cx = FiveWOneH {
                who: name.into(),
                what: "서로 다른 자료 목록 ⇒ 서로 다른 루트 (단사)".into(),
                when: format!("{}번째 목록에서 앞선 목록과 겹침", i + 1),
                r#where: format!("{}  vs  {}", show(prev), show(l)),
                why: format!("두 목록의 루트가 같음: {}", hex8(&root)),
                how: "홀수 층에서 마지막 노드를 복제하면, 그 복제를 실제 자료로 넣은 목록과 구별되지 않는다 (CVE-2012-2459와 같은 꼴)".into(),
            };
            return Verdict::refuted(scope, (i + 1) as u64, cx, vec![]);
        }
        seen.insert(root, l.clone());
    }
    Verdict::proved(
        scope,
        lists.len() as u64,
        vec!["이 범위에서 루트가 겹치는 서로 다른 목록이 없음 (해시 충돌이 아니라 규칙의 접힘만 찾는다)".into()],
    )
}

/// 탐색 2: 한 층 올려 읽기. 짝 (x, y)를 64바이트 자료 leaf(x) ‖ leaf(y) 하나로 바꾼
/// 목록이 원래 목록과 같은 루트를 내는가 (잎과 내부 노드의 혼동).
fn search_lift(name: &str, spec: SpecFn, leaf: LeafFn, max_len: usize) -> Verdict {
    let scope = format!("길이 2~{max_len}의 짝수 길이 목록 전부를 한 층 올려 64바이트 자료로 다시 읽음");
    let mut cases = 0u64;
    for l in all_lists(max_len).iter().filter(|l| l.len() >= 2 && l.len() % 2 == 0) {
        cases += 1;
        let data = to_data(l);
        let lifted: Vec<Data> = data
            .chunks(2)
            .map(|p| [leaf(&p[0]).as_slice(), leaf(&p[1]).as_slice()].concat())
            .collect();
        if spec(&data) == spec(&lifted) {
            let lifted_desc = l
                .chunks(2)
                .map(|p| format!("H({})‖H({})", ALPHABET[p[0]], ALPHABET[p[1]]))
                .collect::<Vec<_>>()
                .join(", ");
            let cx = FiveWOneH {
                who: name.into(),
                what: "자료 목록과 그 목록의 내부 노드 층은 서로 다른 루트를 내야 한다".into(),
                when: format!("{cases}번째 목록"),
                r#where: format!("{}  vs  [64바이트 자료: {}]", show(l), lifted_desc),
                why: format!("자료 {}개짜리 목록과 64바이트 자료 {}개짜리 목록의 루트가 같음: {}", l.len(), lifted.len(), hex8(&spec(&data))),
                how: "잎 해시와 노드 해시를 구별하는 접두가 없으면, 내부 노드를 자료로 내밀 수 있다 (CVE-2017-12842와 같은 꼴)".into(),
            };
            return Verdict::refuted(scope, cases, cx, vec![]);
        }
    }
    Verdict::proved(scope, cases, vec!["잎과 노드가 서로 다른 접두로 해시되어, 한 층 올려 읽어도 루트가 달라짐".into()])
}

#[derive(Debug, Clone, Serialize)]
pub struct SpecRow {
    pub spec: String,
    pub duplicate: Verdict,
    pub lift: Verdict,
}

pub fn run(max_len: usize) -> Vec<SpecRow> {
    let max_len = max_len.clamp(2, 7);
    SPECS
        .iter()
        .map(|&(name, spec, leaf)| SpecRow {
            spec: name.into(),
            duplicate: search_duplicates(name, spec, max_len),
            lift: search_lift(name, spec, leaf, max_len),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_both_bitcoin_cves_and_clears_rfc6962() {
        let rows = run(5);
        let btc = &rows[0];
        assert!(btc.duplicate.refuted, "CVE-2012-2459 꼴을 찾아야 한다");
        assert!(btc.lift.refuted, "CVE-2017-12842 꼴을 찾아야 한다");
        // 홀수 승격은 복제 충돌은 없지만 잎/노드 혼동은 남는다
        assert!(rows[1].duplicate.proved && rows[1].lift.refuted);
        // RFC 6962는 이 범위에서 둘 다 없다
        assert!(rows[2].duplicate.proved && rows[2].lift.proved);
    }

    #[test]
    fn minimal_duplicate_counterexample() {
        let v = search_duplicates("btc", bitcoin, 4);
        let w = v.counterexample.unwrap().r#where;
        assert_eq!(w, "[a, a, a]  vs  [a, a, a, a]", "가장 짧은 반례는 길이 3과 4");
    }
}
