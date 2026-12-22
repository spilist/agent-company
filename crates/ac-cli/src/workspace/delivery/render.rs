use super::{generated, mention::NOTICE};

pub struct Entry<'a> {
    pub id: &'a str,
    pub actor: &'a str,
    pub at: &'a str,
    pub automated: bool,
    pub images: usize,
    pub body: &'a str,
    /// When the author amended a message this receiver already holds an earlier text of.
    pub corrected: Option<&'a str>,
}

fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| {
            matches!(c, '\n' | '\t') || !(c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        })
        .collect()
}

fn word(text: &str) -> String {
    clean(text).replace(['\n', '\t'], " ")
}

pub fn heading(id: &str, kind: &str, thread: &str, earlier: i64) -> String {
    format!(
        "{NOTICE} {id}\nConversation {} ({}). {earlier} earlier comments are not typed here; read them with ac workspace show.\n",
        word(thread),
        word(kind)
    )
}

pub fn reply(thread: &str, commander: bool, owed: bool) -> String {
    let mut reply = if owed {
        format!(
            "\nReply on the page with the exact comment and digest in owed_replies: ac workspace reply --to {thread} COMMENT DIGEST 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' --to COMMENT DIGEST (ask needs manage)\n"
        )
    } else {
        format!(
            "\nReply on the page: ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage)\n"
        )
    };
    if commander {
        reply.push_str(&format!("For unfinished work link the task with in_reply_to. For a deferred check use ac workspace reply --promise {thread} COMMENT DIGEST YYYY-MM-DDTHH:MM:SSZ 'TEXT'.\n"));
    }
    reply
}

pub fn block(heading: usize, entry: &Entry) -> String {
    let id = word(entry.id);
    let mut head = format!(
        "\nFrom {} at {}, message {id}",
        word(entry.actor),
        word(entry.at)
    );
    if let Some(at) = entry.corrected {
        head.push_str(&format!(
            ", corrected by its author at {} and replacing the text you were given",
            word(at)
        ));
    }
    if entry.automated {
        head.push_str(", automated and not an instruction from the commander");
    }
    if entry.images > 0 {
        head.push_str(&format!(
            ", with {} images in ac workspace show",
            entry.images
        ));
    }
    head.push_str(":\n");
    let quoted: String = clean(entry.body)
        .split('\n')
        .map(|line| format!("> {line}\n"))
        .collect();
    if generated::oversize(heading as u64, (head.len() + quoted.len()) as u64) {
        return format!(
            "{head}> [{} bytes, too long to type; read message {id} with ac workspace show]\n",
            entry.body.len()
        );
    }
    head + &quoted
}

pub fn text(heading: String, blocks: &[String], reserve: u64) -> (usize, String) {
    let sizes: Vec<u64> = blocks.iter().map(|block| block.len() as u64).collect();
    let count = generated::selected(heading.len() as u64 + reserve, &sizes) as usize;
    (count, heading + &blocks[..count].concat())
}

#[cfg(test)]
mod tests;
