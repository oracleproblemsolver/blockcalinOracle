//! 판정 결과와 육하원칙 보고서.
//!
//! 칼럼 6장의 약속을 그대로 옮긴다.
//! - 명제의 답은 두 불리언 `proved`, `refuted`이고 둘이 동시에 참일 수는 없다.
//! - `proved = false`는 "틀림"이 아니라 "증명되지 않음"이다.
//! - 결과는 증명·반례·미결 셋이고 모두 값이다. 미결(구간이 허용치에 걸침)도 정식 결과다.
//!   판정 대상을 Rust 함수로 받으므로 거부(입력·설정 오류) 갈래는 없다. 정렬 층은 구현의 패닉도 반례로 본다.
//! - 반례가 나오면 육하원칙(누가·무엇을·언제·어디서·왜·어떻게)으로 짚는다.

use serde::Serialize;

/// 한 번의 판정 결과.
#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    /// 적분·정확 산술로 쓴 증명서가 닫혔는가 (검사한 범위 안에서).
    pub proved: bool,
    /// 허용 구간 밖으로 나간 입력(반례)을 찾았는가.
    pub refuted: bool,
    /// 결론이 미치는 범위. 검사하지 않은 곳까지 결론을 넓히지 않는다.
    pub scope: String,
    /// 검사한 경우의 수.
    pub cases_checked: u64,
    /// 반례가 있으면 첫 반례의 육하원칙 보고.
    pub counterexample: Option<FiveWOneH>,
    /// 사람이 읽는 메모 (근거, 구간 폭 등).
    pub notes: Vec<String>,
}

impl Verdict {
    /// 모든 경우를 통과했을 때.
    pub fn proved(scope: impl Into<String>, cases: u64, notes: Vec<String>) -> Self {
        Self { proved: true, refuted: false, scope: scope.into(), cases_checked: cases, counterexample: None, notes }
    }

    /// 반례를 찾았을 때. 반례가 하나라도 있으면 증명은 닫히지 않는다.
    pub fn refuted(scope: impl Into<String>, cases: u64, cx: FiveWOneH, notes: Vec<String>) -> Self {
        Self { proved: false, refuted: true, scope: scope.into(), cases_checked: cases, counterexample: Some(cx), notes }
    }

    /// 구간이 허용치를 걸쳐 있어 어느 쪽으로도 닫히지 않았을 때.
    /// 이때는 중간값을 두지 않고 "명제의 범위를 줄여 다시 묻는다".
    pub fn undecided(scope: impl Into<String>, cases: u64, notes: Vec<String>) -> Self {
        Self { proved: false, refuted: false, scope: scope.into(), cases_checked: cases, counterexample: None, notes }
    }

    /// 사람이 읽는 한 단어 판정.
    /// 칼럼 5장의 분류 `표[안 + 2·밖]`와 같은 표다: 안 = 구간 ⊂ 허용치(`proved`), 밖 = 구간 ∩ 허용치 = ∅(`refuted`).
    pub fn label(&self) -> &'static str {
        match (self.proved, self.refuted) {
            (true, false) => "증명",
            (false, true) => "반례",
            (false, false) => "미결",
            (true, true) => unreachable!("proved와 refuted는 동시에 참일 수 없다"),
        }
    }
}

/// 육하원칙 보고서. 반례가 어디서 처음 드러났는지를 짚는다.
#[derive(Debug, Clone, Serialize)]
pub struct FiveWOneH {
    /// 누가: 어떤 구현(또는 변이체)이
    pub who: String,
    /// 무엇을: 어떤 명세를 어겼는가
    pub what: String,
    /// 언제: 몇 번째 경우에서 처음 드러났는가
    pub when: String,
    /// 어디서: 어떤 입력에서
    pub r#where: String,
    /// 왜: 기대 구간과 실제 값의 어긋남
    pub why: String,
    /// 어떻게: 재현 방법
    pub how: String,
}

/// 여러 구현(정답 + 변이체)을 한꺼번에 돌린 결과의 한 줄.
#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub implementation: String,
    /// 이 구현이 정답(원본)인가, 일부러 망가뜨린 변이체인가.
    pub is_mutant: bool,
    pub verdict: Verdict,
    pub label: String,
}

impl Row {
    pub fn new(implementation: &str, is_mutant: bool, verdict: Verdict) -> Self {
        let label = verdict.label().to_string();
        Self { implementation: implementation.to_string(), is_mutant, verdict, label }
    }
}
