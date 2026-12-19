//! The screen defect classes the commander has found, each with its fixed pre-install check.
//!
//! Add a new class to `CLASSES`; a rule class names an automatic look rule, and a review-lens
//! class carries the fixed sentence and reason the landing reviewer must answer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detection {
    Rule(&'static str),
    NoticeGuard,
    ReviewLens,
}

pub struct Defect {
    pub id: &'static str,
    pub origins: &'static [&'static str],
    pub detection: Detection,
    pub sentence: &'static str,
    pub reason: &'static str,
}

pub const CLASSES: [Defect; 5] = [
    Defect {
        id: "lingering-notice",
        origins: &["38534dea-4f53-4d59-9d1b-bd5146380c7d"],
        detection: Detection::NoticeGuard,
        sentence: "A notice or error that stays after its time, next input or cause resolves is a defect.",
        reason: "The notice guard rejects a catalog entry without a lifetime, and fake-clock browser tests observe expiry while durable failures remain.",
    },
    Defect {
        id: "horizontal-scroll",
        origins: &["5f34e60d-7abe-4326-b654-2107b3b501fb"],
        detection: Detection::Rule("no-horizontal-overflow"),
        sentence: "The page must not scroll sideways at phone or desktop width.",
        reason: "The installed-build capture measures documentElement.scrollWidth - innerWidth on every screen and fails the comparison.",
    },
    Defect {
        id: "unused-button",
        origins: &["44b865bb-2308-4738-87a6-ffd00b3b4189"],
        detection: Detection::ReviewLens,
        sentence: "Review the screens for a button the commander never uses or that duplicates a nearby control (for example top-bar Terminal, Money and Home, or Close beside the sidebar), and name the one that should go.",
        reason: "Whether a control is useful depends on the commander's habits and intent, which a DOM measurement cannot observe.",
    },
    Defect {
        id: "unclear-region-name",
        origins: &["995da50f-4d8a-4741-a21d-96be06e04cfd"],
        detection: Detection::ReviewLens,
        sentence: "Review region and screen names for words the commander did not understand (for example Conversation with the commander, The board, The company's work), and name a plainer label.",
        reason: "Whether a name is understood is a reading judgment about the commander's vocabulary, not a layout measurement.",
    },
    Defect {
        id: "redundant-go-to-goals",
        origins: &["6927bd67-a32c-4394-b22f-8e0c74142803"],
        detection: Detection::Rule("no-redundant-go-to-goals"),
        sentence: "Go to goals must not be shown while Goals is already visible in the viewport.",
        reason: "The capture measures whether Goals and the Go to goals shortcut are both on screen and fails the comparison when they are.",
    },
];

pub fn classes() -> &'static [Defect] {
    &CLASSES
}

/// The fixed sentences appended to every landing reviewer instruction for classes a DOM rule cannot decide.
pub fn review_lens() -> String {
    let mut lens = String::from(
        "Fixed review lens beyond the automatic screen rules (answer each with pass or blocker and a reason):",
    );
    for defect in CLASSES
        .iter()
        .filter(|d| d.detection == Detection::ReviewLens)
    {
        lens.push_str(&format!(
            " [{}] {} Reason it cannot be automatic: {}",
            defect.id, defect.sentence, defect.reason
        ));
    }
    lens
}

/// The full independent-review instruction; the fixed lens always accompanies the diff.
pub fn review_instruction() -> String {
    format!(
        "요구사항의 조건마다 diff와 검증 기록으로 의도가 아닌 관찰된 주장을 보고 pass/blocker와 근거 한 줄을 구조화해 답하세요. verdict는 pass, blocker, unknown 중 하나, detail은 한 줄 요약, conditions는 condition, verdict, basis를 가진 목록으로 답하세요. {}",
        review_lens()
    )
}

#[test]
fn registry_names_the_five_classes_with_origins_and_fixed_lens_text() {
    let ids: Vec<_> = classes().iter().map(|defect| defect.id).collect();
    assert_eq!(
        ids,
        [
            "lingering-notice",
            "horizontal-scroll",
            "unused-button",
            "unclear-region-name",
            "redundant-go-to-goals",
        ]
    );
    let lens = review_lens();
    let mut automatic = 0;
    let mut review = 0;
    for defect in classes() {
        assert!(
            !defect.origins.is_empty(),
            "{} needs a commander origin",
            defect.id
        );
        for origin in defect.origins {
            assert_eq!(origin.len(), 36, "{} has a full origin id", defect.id);
            assert!(
                origin.chars().all(|c| c.is_ascii_hexdigit() || c == '-'),
                "{}",
                defect.id
            );
        }
        assert!(!defect.sentence.trim().is_empty(), "{} sentence", defect.id);
        assert!(!defect.reason.trim().is_empty(), "{} reason", defect.id);
        match defect.detection {
            Detection::Rule(_) => automatic += 1,
            Detection::NoticeGuard => automatic += 1,
            Detection::ReviewLens => {
                review += 1;
                assert!(
                    lens.contains(defect.sentence),
                    "{} lens sentence",
                    defect.id
                );
                assert!(lens.contains(defect.reason), "{} lens reason", defect.id);
            }
        }
    }
    assert_eq!((automatic, review), (3, 2));
}
