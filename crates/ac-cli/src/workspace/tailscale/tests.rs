use super::{
    AclEffect, Effect,
    policy::{self, APPROVE, DONE, LATER},
};
use serde_json::json;

fn effect() -> AclEffect {
    AclEffect {
        source: "tag:grokbot".into(),
        service: "svc:ac".into(),
        port: 10000,
        base_etag: "\"v1\"".into(),
        preview: None,
    }
}

#[test]
fn policy_plan_adds_one_service_grant_and_preserves_existing_policy() {
    let base = json!({
        "acls": [{"action":"accept","src":["tag:grokbot"],"dst":["100.64.0.1:10000"]}],
        "tagOwners": {"tag:grokbot": ["autogroup:admin"]},
        "groups": {"group:ops": ["member"]}
    });
    let planned = policy::plan(&base, &effect()).unwrap();
    assert!(planned.changed);
    assert_eq!(planned.policy["acls"], base["acls"]);
    assert_eq!(planned.policy["tagOwners"], base["tagOwners"]);
    assert_eq!(planned.policy["groups"], base["groups"]);
    assert_eq!(
        planned.policy["grants"],
        json!([{"src":["tag:grokbot"],"dst":["svc:ac"],"ip":["tcp:10000"]}])
    );
    assert!(planned.diff.contains("+\"svc:ac\"") || planned.diff.contains("svc:ac"));
    assert!(planned.diff.contains("tcp:10000"));
    let again = policy::plan(&planned.policy, &effect()).unwrap();
    assert!(!again.changed);
    assert_eq!(again.policy, planned.policy);
}

#[test]
fn policy_plan_refuses_malformed_grants_and_bad_service_names() {
    let malformed = json!({"grants": "not-an-array"});
    assert!(policy::plan(&malformed, &effect()).is_err());
    let mut bad = effect();
    bad.service = "device".into();
    assert!(policy::plan(&json!({}), &bad).is_err());
    bad.service = "100.64.0.1".into();
    assert!(policy::plan(&json!({}), &bad).is_err());
    bad.service = "svc:Bad_Name".into();
    assert!(policy::plan(&json!({}), &bad).is_err());
}

fn setup() -> Effect {
    Effect::Setup(super::SetupEffect {
        source: "tag:grokbot".into(),
        service: "svc:ac".into(),
        port: 10000,
    })
}

#[test]
fn question_effects_require_the_commander_and_exact_approval_option() {
    let acl = Effect::Acl(effect());
    assert!(policy::validate_presentation(&acl, "Apply?", "").is_err());
    for (effect, respondent, options, accepted) in [
        (&acl, "commander", &[APPROVE, LATER][..], true),
        (&acl, "worker-a", &[APPROVE, LATER], false),
        (&acl, "commander", &[LATER], false),
        (&setup(), "commander", &[DONE], true),
        (&setup(), "commander", &[APPROVE], false),
    ] {
        let options: Vec<_> = options.iter().map(|one| one.to_string()).collect();
        let judged = policy::validate_question_effect(effect, respondent, &options);
        assert_eq!(judged.is_ok(), accepted, "{respondent} {options:?}");
    }
}

#[test]
fn commander_approval_accepts_direct_and_recognized_exact_choices_only() {
    let acl = Effect::Acl(effect());
    for (effect, respondent, actor, recognized, body, approved) in [
        (&acl, "commander", "commander", None, " 적용 \n", true),
        (
            &acl,
            "commander",
            "commander",
            Some(APPROVE),
            "적용해 주세요",
            true,
        ),
        (&acl, "commander", "main", None, APPROVE, false),
        (&acl, "commander", "worker-a", None, APPROVE, false),
        (&acl, "worker-a", "commander", None, APPROVE, false),
        (&acl, "commander", "commander", None, LATER, false),
        (&acl, "commander", "commander", Some("설치"), "설치", false),
        (&setup(), "commander", "commander", None, DONE, true),
        (&setup(), "commander", "commander", None, APPROVE, false),
    ] {
        assert_eq!(
            policy::approved_choice(effect, respondent, actor, recognized, body),
            approved,
            "{respondent} {actor} {recognized:?} {body}"
        );
    }
}

#[test]
fn url_is_derived_from_service_tailnet_and_port_not_a_host_name() {
    let first = policy::url("svc:ac", 10000, "example.com").unwrap();
    assert_eq!(first, "https://ac.example.com:10000/mcp");
    assert_eq!(first, policy::url("svc:ac", 10000, "example.com").unwrap());
    assert!(policy::url("device", 10000, "example.com").is_err());
    assert!(policy::url("svc:ac", 0, "example.com").is_err());
    assert!(policy::url("svc:ac", 10000, "host/host").is_err());
}

#[test]
fn approval_preview_is_bound_to_the_policy_plan_and_displayed_lines() {
    let base = json!({"acls": [], "hosts": {"existing": "100.64.0.8"}});
    let planned = policy::plan(&base, &effect()).unwrap();
    let bound = policy::bind_preview(&base, effect(), &planned).unwrap();
    let preview = bound.preview.as_ref().unwrap();
    let shown = policy::grounds(&preview.diff);
    assert!(policy::approval_matches_recorded_choice(
        &Effect::Acl(bound.clone()),
        Some(&preview.digest)
    ));
    assert!(!policy::approval_matches_recorded_choice(
        &Effect::Acl(bound.clone()),
        None
    ));
    assert!(policy::validate_for_apply(&bound, &base, &planned, &preview.summary, &shown,).is_ok());
    assert!(
        policy::validate_for_apply(
            &bound,
            &base,
            &planned,
            &preview.summary,
            &format!("{shown}+different visible rule\n"),
        )
        .is_err()
    );

    let mut changed_base = base;
    changed_base["hosts"]["concurrent"] = json!("100.64.0.9");
    let changed_plan = policy::plan(&changed_base, &bound).unwrap();
    assert!(
        policy::validate_for_apply(
            &bound,
            &changed_base,
            &changed_plan,
            &preview.summary,
            &shown,
        )
        .is_err()
    );
}
