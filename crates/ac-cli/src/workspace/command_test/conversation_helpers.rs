use super::*;

pub(super) fn upload_image(w: &Workspace) -> Value {
    let token = fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::post(format!("{}/api/images", w.endpoint))
        .header("authorization", format!("Bearer {token}"))
        .send(&b"\x89PNG\r\n\x1a\nfixture"[..])
        .unwrap();
    response.body_mut().read_json().unwrap()
}

pub(super) fn create_mission(w: &Workspace, main: &str) -> String {
    w.apply("goal", "worker-a", interpret(w, main))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned()
}
