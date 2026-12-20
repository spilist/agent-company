use super::{Result, env, fs};
fn gh(args: &[&str]) -> Result {
    let home = std::path::PathBuf::from(env::var("HOME")?);
    if env::var("OPENGATEWAY_API_KEY").is_ok() {
        return Err("gh received OPENGATEWAY_API_KEY".into());
    }
    if args.contains(&"--paginate") {
        fs::write(home.join("listed"), "")?;
        print!("{}", fs::read_to_string(home.join("comments"))?);
        return Ok(());
    }
    if args
        .iter()
        .any(|arg| arg.contains("application/vnd.github.diff"))
    {
        if env::var("CASE").as_deref() == Ok("during-diff") {
            fs::copy(home.join("now"), home.join("active"))?;
        }
        fs::write(home.join("diffed"), "")?;
        println!("synthetic diff");
        return Ok(());
    }
    if let Some(index) = args.iter().position(|arg| *arg == "-X") {
        let method = args.get(index + 1).ok_or("missing method")?;
        let url = args.get(index + 2).ok_or("missing url")?;
        let body = args
            .last()
            .and_then(|arg| arg.strip_prefix("body=@"))
            .ok_or("missing body")?;
        fs::write(home.join("method"), format!("{method} {url}"))?;
        fs::copy(body, home.join("posted"))?;
        return Ok(());
    }
    if !home.join("read").exists() {
        fs::write(home.join("read"), "")?;
        print!("{}", fs::read_to_string(home.join("first"))?);
    } else if matches!(
        env::var("CASE").as_deref(),
        Ok("during-diff" | "during-npm")
    ) {
        let state = if home.join("active").exists() {
            "active"
        } else {
            "first"
        };
        print!("{}", fs::read_to_string(home.join(state))?);
    } else if env::var("CASE").as_deref() == Ok("read-error") {
        return Err("synthetic live read failure".into());
    } else if env::var("CASE").as_deref() == Ok("during-list") && !home.join("listed").exists() {
        print!("{}", fs::read_to_string(home.join("first"))?);
    } else {
        print!("{}", fs::read_to_string(home.join("now"))?);
    }
    Ok(())
}
fn npm(args: &[&str]) -> Result {
    if env::var("OPENGATEWAY_API_KEY").is_ok() || env::var("GH_TOKEN").is_ok() {
        return Err("npm received a token".into());
    }
    let prefix = args
        .windows(2)
        .find(|pair| pair[0] == "--prefix")
        .map(|pair| pair[1])
        .ok_or("missing npm prefix")?;
    let home = std::path::PathBuf::from(env::var("HOME")?);
    if env::var("CASE").as_deref() == Ok("during-npm") {
        fs::copy(home.join("now"), home.join("active"))?;
    }
    fs::write(home.join("installed"), "")?;
    let bin = std::path::Path::new(prefix).join("bin");
    fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env::current_exe()?, bin.join("pi"))?;
    Ok(())
}
fn pi() -> Result {
    if env::var("OPENGATEWAY_API_KEY").ok().as_deref() != Some("offline-sentinel")
        || env::var("GH_TOKEN").is_ok()
    {
        return Err("Pi did not receive only the OpenGateway key".into());
    }
    fs::write(
        std::path::PathBuf::from(env::var("HOME")?).join("pi-invoked"),
        "",
    )?;
    println!("synthetic verdict");
    Ok(())
}
pub fn run() -> Option<Result> {
    env::var_os("OG_REVIEW_FIXTURE")?;
    let mut raw = env::args();
    let program = raw.next()?;
    let rest: Vec<String> = raw.collect();
    let args: Vec<&str> = rest.iter().map(String::as_str).collect();
    match std::path::Path::new(&program).file_name()?.to_str()? {
        "gh" => Some(gh(&args)),
        "npm" => Some(npm(&args)),
        "pi" => Some(pi()),
        _ => None,
    }
}
