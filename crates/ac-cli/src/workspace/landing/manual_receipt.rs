use super::*;

pub(super) fn receipt(gh: &GitHub, number: u64, head: &str, pr: &Value) -> Result<Receipt> {
    external::collect(gh, number, head, field(&pr["base"], "sha")?)
}

pub(super) use external::Receipt;

// A supplementary receipt still needs a fresh main decision on both live reads.
pub(super) fn renewed(row: &Value, current: &Receipt, head: &str, base: &str) -> bool {
    let Some(rest) = row["observation"]
        .as_str()
        .and_then(|s| s.strip_prefix(&format!("Reviewed head: {head}, Base: ")))
    else {
        return false;
    };
    let sha256 = |s: &str| s.split(',').next().is_some_and(|s| s.len() == 64 && oid(s));
    current.evidence["reference"] == row["reference"]
        && rest
            .split_once(", review SHA256 ")
            .is_some_and(|(old, hashes)| {
                oid(old)
                    && old != base
                    && hashes
                        .split_once(", discussion SHA256 ")
                        .is_some_and(|(body, discussion)| sha256(body) && sha256(discussion))
            })
}
