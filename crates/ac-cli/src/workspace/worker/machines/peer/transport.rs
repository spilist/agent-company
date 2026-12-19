use super::{Result, Value};
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ANSWER: Duration = Duration::from_secs(120);

/// Read only this worker's facts. A missing key before registration is normal.
/// A failed keyed read cannot authorize cleanup.
pub(super) fn facts(endpoint: &str, key: &Path, task: &Value, release: bool) -> Result<Value> {
    if !key.try_exists()? {
        return Ok(Value::Null);
    }
    let task = task.as_str().ok_or("Missing worker task")?;
    crate::journal::store::validate_key(task)?;
    let route = format!("worker-facts?task={task}&retirement=true&release={release}");
    crate::workspace::client::json_call(endpoint, key, &route, None)
}

/// Keep a missing sequence field (old controller) distinct from an absent reading.
pub(super) fn recheck(mut now: Value, seen: &Value, release: bool) -> Result<Option<u64>> {
    let sequence = if release && !now.is_null() {
        let value = now
            .as_object_mut()
            .and_then(|map| map.remove("limit_sequence"))
            .ok_or("Update the controller before releasing this worker")?;
        serde_json::from_value(value)?
    } else {
        None
    };
    if &now != seen {
        return Err("The worker task changed before cleanup. Keeping the slot.".into());
    }
    Ok(sequence)
}

/// Sends one request to the controller command and reads its one JSON answer.
/// A missing or late answer changes nothing here; the same request is sent again next tick.
pub(super) fn ask(command: &[&str], request: &Value) -> Result<Value> {
    let (program, args) = command.split_first().ok_or("Name the controller command")?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("No controller input")?
        .write_all(request.to_string().as_bytes())?;
    let mut stdout = child.stdout.take().ok_or("No controller output")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = (&mut stdout).take(1024 * 1024).read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + ANSWER;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The controller did not answer; nothing was changed here".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let bytes = reader.join().map_err(|_| "Controller output was lost")?;
    if !status.success() {
        return Err(format!("The controller refused: {status}; nothing was changed here").into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}
