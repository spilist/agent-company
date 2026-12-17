use super::*;

pub(super) fn upload_image(w: &Workspace) -> Value {
    let path = w.directory.path().join("fixture.png");
    fs::write(&path, b"\x89PNG\r\n\x1a\nfixture").unwrap();
    super::super::success(
        super::super::Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "upload-image", &w.endpoint])
            .arg(w.credential("commander"))
            .arg(path)
            .output()
            .unwrap(),
    )
}

pub(super) fn create_mission(w: &Workspace, main: &str) -> String {
    w.apply("goal", "worker-a", interpret(w, main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}

pub(super) fn commission_main(w: &Workspace, id: &str) {
    w.apply(id,"commander",json!({"operation":"commission","role":"main","sessions":["worker-a","worker-b"],"scope":{"kind":"company"},"capabilities":["create","work","manage","assess","publish"],"source":w.show()["comments"][0]["source"],"reason":"Bounded fixture standing responsibility"}));
}
