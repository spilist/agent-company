pub(crate) mod generated;

pub(crate) fn attribute_all(rows: &[generated::Row]) -> Vec<generated::Sender> {
    let mut seen = Vec::new();
    rows.iter()
        .map(|row| {
            let sender = generated::row_sender(&seen, row);
            seen.extend(generated::row_counted(row));
            sender
        })
        .collect()
}
