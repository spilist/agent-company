use super::Result;
use super::promise_detection::{Candidate, Classification, Judge};
use crate::journal::Source;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
struct Case {
    id: String,
    text: String,
    label: String,
    #[serde(default)]
    recorded: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Score {
    pub threshold: f64,
    pub true_promises: usize,
    pub false_positives: usize,
    pub true_negatives: usize,
    pub missed_promises: usize,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Report {
    pub cases: usize,
    pub suppressed: usize,
    pub judged: usize,
    pub scores: Vec<Score>,
}

fn source(id: &str) -> Source {
    Source {
        session: "corpus".into(),
        event: id.into(),
        snapshot: "0".repeat(64),
    }
}

fn corpus() -> Result<Vec<Case>> {
    Ok(serde_json::from_str(include_str!("promise_corpus.json"))?)
}

pub(crate) fn score<J: Judge>(judge: &J, thresholds: &[f64]) -> Result<Report> {
    for threshold in thresholds {
        if !threshold.is_finite() || !(0.0..=1.0).contains(threshold) {
            return Err("Promise screening threshold must be between zero and one".into());
        }
    }
    let cases = corpus()?;
    if cases
        .iter()
        .any(|case| case.label != "promise" && case.label != "not_promise")
    {
        return Err("Promise corpus labels must be promise or not_promise".into());
    }
    let mut suppressed = 0;
    let mut judged = Vec::new();
    for case in &cases {
        if case.recorded {
            let s = source(&case.id);
            if super::promise_detection::unrecorded_probability(
                Candidate {
                    source: &s,
                    text: &case.text,
                },
                [source(&case.id)],
                judge,
                0.0,
            )?
            .is_some()
            {
                return Err(format!("Recorded corpus case {} was not suppressed", case.id).into());
            }
            suppressed += 1;
            continue;
        }
        let assessment = judge.assess(&case.text)?;
        if !assessment.probability.is_finite() || !(0.0..=1.0).contains(&assessment.probability) {
            return Err("Promise screening probability must be between zero and one".into());
        }
        judged.push((case, assessment));
    }
    let scores = thresholds
        .iter()
        .map(|&threshold| {
            let mut true_promises = 0;
            let mut false_positives = 0;
            let mut true_negatives = 0;
            let mut missed_promises = 0;
            for (case, assessment) in &judged {
                let predicted = assessment.classification == Classification::Promise
                    && assessment.probability >= threshold;
                match (case.label.as_str(), predicted) {
                    ("promise", true) => true_promises += 1,
                    ("promise", false) => missed_promises += 1,
                    ("not_promise", true) => false_positives += 1,
                    ("not_promise", false) => true_negatives += 1,
                    _ => unreachable!("validated labels"),
                }
            }
            let precision = (true_promises + false_positives > 0)
                .then(|| true_promises as f64 / (true_promises + false_positives) as f64);
            let recall = (true_promises + missed_promises > 0)
                .then(|| true_promises as f64 / (true_promises + missed_promises) as f64);
            Score {
                threshold,
                true_promises,
                false_positives,
                true_negatives,
                missed_promises,
                precision,
                recall,
            }
        })
        .collect();
    Ok(Report {
        cases: cases.len(),
        suppressed,
        judged: judged.len(),
        scores,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fixed {
        calls: Cell<usize>,
    }
    impl Judge for Fixed {
        fn assess(&self, text: &str) -> Result<super::super::promise_detection::Assessment> {
            self.calls.set(self.calls.get() + 1);
            let (classification, probability) = match text {
                "바꾸겠습니다." => (Classification::Promise, 0.90),
                "두 저장소 모두 이 방향의 작업은 아직 열지 않았습니다. ac 로드맵의 앞 단계(규칙 차이표, 사실 계산 증명)가 끝난 뒤에 열겠습니다." => {
                    (Classification::Promise, 0.92)
                }
                "앞 단계가 끝난 뒤에 열겠습니다." => (Classification::Promise, 0.81),
                "두 저장소 모두 이 방향의 작업은 아직 열지 않았습니다." => {
                    (Classification::NotPromise, 0.10)
                }
                "바꿨습니다." => (Classification::NotPromise, 0.05),
                "규칙 차이표를 작성하고 있습니다." => {
                    (Classification::NotPromise, 0.20)
                }
                "음 결정 api 를 쓰겠다는 건 좋은 오해고 좋지만 내 말은 openai decisions api 를 저지능 모델로 ac 내에서 적극 쓰자는 뜻이었음." => {
                    (Classification::NotPromise, 0.15)
                }
                _ => panic!("unexpected corpus text: {text}"),
            };
            Ok(super::super::promise_detection::Assessment {
                classification,
                probability,
            })
        }
    }

    struct Failing;
    impl Judge for Failing {
        fn assess(&self, _: &str) -> Result<super::super::promise_detection::Assessment> {
            Err("judge unavailable".into())
        }
    }

    #[test]
    fn corpus_scores_every_threshold_from_one_judge_call_per_language_case() {
        let judge = Fixed {
            calls: Cell::new(0),
        };
        let report = score(&judge, &[0.5, 0.8, 0.85, 0.95]).unwrap();
        assert_eq!(report.cases, 8);
        assert_eq!(report.suppressed, 1);
        assert_eq!(report.judged, 7);
        assert_eq!(judge.calls.get(), 7);
        let at_50 = &report.scores[0];
        assert_eq!(
            (
                at_50.true_promises,
                at_50.false_positives,
                at_50.true_negatives,
                at_50.missed_promises
            ),
            (3, 0, 4, 0)
        );
        let at_85 = &report.scores[2];
        assert_eq!(
            (
                at_85.true_promises,
                at_85.false_positives,
                at_85.true_negatives,
                at_85.missed_promises
            ),
            (2, 0, 4, 1)
        );
        let at_95 = &report.scores[3];
        assert_eq!(at_95.missed_promises, 3);
        assert_eq!(at_95.precision, None);
    }

    #[test]
    fn judge_failure_is_an_error_not_zero_findings() {
        assert!(score(&Failing, &[0.8]).is_err());
    }

    #[test]
    fn invalid_threshold_and_corpus_labels_are_rejected() {
        let judge = Fixed {
            calls: Cell::new(0),
        };
        assert!(score(&judge, &[f64::NAN]).is_err());
        assert!(score(&judge, &[1.1]).is_err());
        let rows = corpus().unwrap();
        assert!(rows.iter().any(|row| row.recorded));
        assert!(rows.iter().any(|row| row.label == "promise"));
        assert!(rows.iter().any(|row| row.label == "not_promise"));
    }
}
