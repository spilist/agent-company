use crate::{
    conversations::reader::instant,
    workspace::origin::{self, Claim, Sender},
};
use ac_agents::ReceiptRow;
use std::{fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Basis {
    Automated(String),
    Withdrawn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Record {
    pub id: Option<String>,
    pub text: String,
    pub second: Option<i64>,
    pub basis: Basis,
}

fn second(timestamp: Option<&str>) -> Option<i64> {
    instant(timestamp?).map(|time| time.unix_timestamp())
}

fn record(row: ReceiptRow) -> Option<Record> {
    match row {
        ReceiptRow::Withdrawn { text, queued_at } => Some(Record {
            id: None,
            text,
            second: second(queued_at.as_deref()),
            basis: Basis::Withdrawn,
        }),
        ReceiptRow::Delivered {
            id,
            text,
            delivered_at,
            marks,
            origin_kind,
        } => {
            let marked = origin::marked(
                marks.automated,
                marks.meta,
                marks.summary,
                marks.sidechain,
                marks.headless,
            );
            if origin::sender_of(marks.person, marked, Claim::None) != Sender::Automated {
                return None;
            }
            let label = if marks.meta {
                "meta".to_owned()
            } else if marks.automated {
                origin_kind.unwrap_or_else(|| "system".to_owned())
            } else {
                return None;
            };
            Some(Record {
                id,
                text,
                second: second(delivered_at.as_deref()),
                basis: Basis::Automated(label),
            })
        }
    }
}

pub(super) fn read(provider: &str, log: &Path) -> Vec<Record> {
    let (Some(adapter), Ok(bytes)) = (ac_agents::agent(provider), fs::read(log)) else {
        return Vec::new();
    };
    adapter
        .unarchived_receipt_rows(&bytes)
        .into_iter()
        .filter_map(record)
        .collect()
}
