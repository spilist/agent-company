pub(crate) fn return_rules(db: &rusqlite::Connection) -> crate::workspace::Result<()> {
    use rusqlite::functions::FunctionFlags;
    db.create_scalar_function(
        "recover_worker_route",
        4,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(crate::workspace::generated::recover_worker_route(
                c.get(0)?,
                c.get(1)?,
                c.get(2)?,
                c.get(3)?,
            ))
        },
    )?;
    Ok(())
}
