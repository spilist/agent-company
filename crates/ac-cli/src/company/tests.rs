use super::*;
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn source() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/Company Vocabulary.yaml"),
    )
    .unwrap()
}

#[test]
fn projection_matches_lean_for_every_endpoint_and_selected_subset() {
    let mut cases = Vec::new();
    let mut actual = Vec::new();
    for bits in 0..16 {
        let selected: Vec<String> = ["a", "b", "c", "d"]
            .iter()
            .enumerate()
            .filter(|(i, _)| bits & (1 << i) != 0)
            .map(|(_, id)| (*id).into())
            .collect();
        for source in ["a", "b", "c", "d", "missing", ""] {
            for target in ["a", "b", "c", "d", "missing", ""] {
                cases.push(json!({"selected":selected,"source":source,"target":target}));
                actual.push(generated::visible(&selected, source, target));
            }
        }
    }
    let exe =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/company/spec/.lake/build/bin/companyspec");
    let mut child = Command::new(exe)
        .arg("eval")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(serde_json::to_string(&cases).unwrap().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(
        actual,
        serde_json::from_slice::<Vec<bool>>(&output.stdout).unwrap()
    );
}

#[test]
fn catalogue_rejects_dangling_and_duplicate_references_before_projection() {
    let original: serde_json::Value = serde_saphyr::from_str(&source()).unwrap();
    let mutations = [
        ("/relations/0/target", json!("absent")),
        ("/relations/0/label", json!("  ")),
        ("/views/0/members/0", json!("absent")),
        ("/views/0/id", json!("bad id")),
        ("/concepts/main/kind", json!("commander")),
        ("/concepts/main/label", json!("")),
        ("/bindings/0/concept", json!("absent")),
        ("/schema", json!("ac.company/unknown")),
    ];
    for (path, value) in mutations {
        let mut changed = original.clone();
        *changed.pointer_mut(path).unwrap() = value;
        assert!(parse(&changed.to_string()).is_err(), "{path}");
    }
    for path in ["/relations", "/views", "/views/0/members"] {
        let mut changed = original.clone();
        let values = changed.pointer_mut(path).unwrap().as_array_mut().unwrap();
        values.push(values[0].clone());
        assert!(parse(&changed.to_string()).is_err(), "{path}");
    }
    assert!(parse(&format!("{}\nschema: duplicate\n", source())).is_err());
    assert!(parse(&format!("{}\nunrecognized: true\n", source())).is_err());
}

#[test]
fn authored_changes_reach_all_views_with_exact_text_and_source_digest() {
    let mut catalogue = parse(&source()).unwrap();
    catalogue.concepts.get_mut("work").unwrap().label = "Task <changed> & \"quoted\"".into();
    catalogue.relations.push(Relation {
        source: "main".into(),
        target: "goal".into(),
        label: "new declared relation".into(),
    });
    let projection = project(&catalogue, "test.yaml", b"new source");
    assert_eq!(projection.sha256, digest(b"new source"));
    for view in &projection.views {
        if let Some(node) = view.nodes.iter().find(|node| node.id == "work") {
            assert_eq!(node.concept.label, "Task <changed> & \"quoted\"");
        }
        let ids: Vec<_> = view.nodes.iter().map(|node| node.id.to_string()).collect();
        for edge in &view.edges {
            assert!(ids.contains(&edge.source) && ids.contains(&edge.target));
            assert!(
                catalogue
                    .relations
                    .iter()
                    .any(|declared| std::ptr::eq(declared, *edge))
            );
        }
    }
    assert!(
        projection
            .views
            .iter()
            .find(|view| view.id == "command")
            .unwrap()
            .edges
            .iter()
            .any(|edge| edge.label == "new declared relation")
    );
}
