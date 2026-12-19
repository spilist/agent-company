use super::Result;
use crate::journal::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classification {
    Promise,
    NotPromise,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Assessment {
    pub classification: Classification,
    pub probability: f64,
}

pub trait Judge {
    fn assess(&self, text: &str) -> Result<Assessment>;
}

pub struct Candidate<'a> {
    pub source: &'a Source,
    pub text: &'a str,
}

pub fn unrecorded_probability<J: Judge>(
    candidate: Candidate<'_>,
    recorded: impl IntoIterator<Item = Source>,
    judge: &J,
    threshold: f64,
) -> Result<Option<f64>> {
    if !(0.0..=1.0).contains(&threshold) {
        return Err("Promise screening threshold must be between zero and one".into());
    }
    if recorded
        .into_iter()
        .any(|source| &source == candidate.source)
    {
        return Ok(None);
    }
    let assessment = judge.assess(candidate.text)?;
    if !assessment.probability.is_finite() || !(0.0..=1.0).contains(&assessment.probability) {
        return Err("Promise screening probability must be between zero and one".into());
    }
    Ok((assessment.classification == Classification::Promise
        && assessment.probability >= threshold)
        .then_some(assessment.probability))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fixed(Classification, f64, Cell<usize>);
    impl Judge for Fixed {
        fn assess(&self, _: &str) -> Result<Assessment> {
            self.2.set(self.2.get() + 1);
            Ok(Assessment {
                classification: self.0,
                probability: self.1,
            })
        }
    }

    fn source() -> Source {
        Source {
            session: "cli".into(),
            event: "e".into(),
            snapshot: "d".into(),
        }
    }

    #[test]
    fn existing_records_never_reach_the_judge() {
        let model = Fixed(Classification::Promise, 0.99, Cell::new(0));
        let found = unrecorded_probability(
            Candidate {
                source: &source(),
                text: "I will do it",
            },
            [source()],
            &model,
            0.8,
        )
        .unwrap();
        assert!(found.is_none());
        assert_eq!(model.2.get(), 0);
    }

    #[test]
    fn threshold_and_negative_class_are_both_required() {
        let model = Fixed(Classification::Promise, 0.79, Cell::new(0));
        assert!(
            unrecorded_probability(
                Candidate {
                    source: &source(),
                    text: "I will do it"
                },
                [],
                &model,
                0.8
            )
            .unwrap()
            .is_none()
        );
        let no = Fixed(Classification::NotPromise, 0.99, Cell::new(0));
        assert!(
            unrecorded_probability(
                Candidate {
                    source: &source(),
                    text: "Done"
                },
                [],
                &no,
                0.8
            )
            .unwrap()
            .is_none()
        );
        let yes = Fixed(Classification::Promise, 0.8, Cell::new(0));
        assert_eq!(
            unrecorded_probability(
                Candidate {
                    source: &source(),
                    text: "I will do it"
                },
                [],
                &yes,
                0.8
            )
            .unwrap(),
            Some(0.8)
        );
    }

    #[test]
    fn corpus_is_nonempty_labelled_and_keeps_both_classes() {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("promise_corpus.json")).unwrap();
        assert!(
            rows.iter()
                .all(|row| !row["id"].as_str().unwrap().is_empty()
                    && !row["text"].as_str().unwrap().trim().is_empty()
                    && matches!(row["label"].as_str(), Some("promise" | "not_promise")))
        );
        assert!(rows.iter().any(|row| row["label"] == "promise"));
        assert!(rows.iter().any(|row| row["label"] == "not_promise"));
    }
}
