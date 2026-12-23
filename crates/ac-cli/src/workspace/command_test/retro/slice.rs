use super::support::{
    accept, link, listed, mission, next_retro, retro_body, row, setup, standing_of,
};
use super::{Workspace, effect::claim};

#[test]
fn rows_stay_inside_the_budget_and_rotate_until_every_acceptance_was_compared() {
    let (mut w, thread) = setup();
    let mission = mission(&w);
    let long = "가".repeat(48);
    let open: Vec<_> = (0..12)
        .map(|i| link(&w, &thread, &mission, &format!("f{i:02}"), &long))
        .collect();
    // Open work alone fills the whole budget, beyond the share it keeps beside acceptances.
    next_retro(&mut w);
    assert!(listed(&w).len() >= 4, "{:?}", listed(&w));
    let accepted: Vec<_> = (0..8)
        .map(|i| {
            let task = link(&w, &thread, &mission, &format!("p{i:02}"), &long);
            accept(&w, &task, &format!("acc{i:02}"));
            task
        })
        .collect();
    let shown = |w: &Workspace, among: &[String]| -> Vec<String> {
        let view = w.show();
        let body = retro_body(&view);
        assert!(body.contains("외 "), "{body}");
        let listed = listed(w);
        for task in &listed {
            assert!(row(body, task).len() < 384, "{body}");
        }
        listed.into_iter().filter(|t| among.contains(t)).collect()
    };

    next_retro(&mut w);
    let first = shown(&w, &accepted);
    let first_open = shown(&w, &open);
    let late = accepted.iter().find(|task| !first.contains(task)).unwrap();
    assert!(!first_open.is_empty());

    next_retro(&mut w);
    let second = shown(&w, &accepted);
    assert!(second.contains(late), "{late} {second:?}");
    let compared = first.iter().find(|task| second.contains(task)).unwrap();
    assert!(shown(&w, &open).iter().any(|t| !first_open.contains(t)));
    // One look is not a comparison, two are.
    claim(
        &w,
        "too-early",
        "commander",
        late,
        "improved 9/12->1/10 timing",
    );
    assert!(standing_of(&w, late).contains("비교 기회 없음"));
    claim(
        &w,
        "improved",
        "commander",
        compared,
        "improved 9/12->1/10 timing",
    );
    assert!(standing_of(&w, compared).contains("효과 확인"));

    let mut looks = 1;
    for _ in 0..8 {
        next_retro(&mut w);
        assert!(!listed(&w).contains(compared));
        assert!(!shown(&w, &open).is_empty());
        looks += usize::from(shown(&w, &accepted).contains(late));
        if looks == 2 {
            return;
        }
    }
    panic!("{late} was not listed again");
}
