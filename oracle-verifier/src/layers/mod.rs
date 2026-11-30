//! 블록체인 오라클의 판정 층들.
//!
//! - `exp_fixed`   : 계산 층 — 온체인 고정소수 exp (나머지 사다리, 부등식 명세)
//! - `median`      : 집계 층 — 보고자 지분 그래프의 가중 중앙값 (순서 명세, 전수)
//! - `sorting`     : 집계 앞단 — 체인 밖 노드의 부동소수 보고값 정렬 (약한/강한 명세)
//! - `merkle`      : 자료 묶음 — 머클 루트 구현이 명세와 같은가 (대수 명세, 모든 크기)
//! - `merkle_spec` : 자료 묶음 — 명세 자체가 단사인가 (CVE-2012-2459, CVE-2017-12842)
//! - `curve`       : 서명 — 작은 소수체 타원곡선 점 덧셈 (같음 술어의 층마다)
//! - `feeds`       : 진실 층 — 시세 그래프의 사이클과 세계 증인
pub mod curve;
pub mod exp_fixed;
pub mod feeds;
pub mod median;
pub mod merkle;
pub mod merkle_spec;
pub mod sorting;
