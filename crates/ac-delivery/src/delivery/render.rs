use super::generated;
use ac_sessions::mention::NOTICE;

pub struct Entry<'a> {
    pub id: &'a str,
    pub actor: &'a str,
    pub at: &'a str,
    pub automated: bool,
    pub wait_notice: bool,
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

fn reply(thread: &str, commander: bool, connected: bool, waits: bool) -> String {
    if connected {
        return "\nAnswer here in this terminal. ac copies your answer to the page.\n".into();
    }
    let action = if waits {
        "A reply can wake the worker if the task is waiting for input. For an unchanged wait, skip confirmation. For new evidence or direction, use"
    } else {
        "Reply on the page:"
    };
    let mut reply = format!(
        "\n{action} ac workspace reply {thread} 'TEXT'\nAsk the commander a decision on the page: ac workspace ask {thread} 'TEXT' (ask needs manage, or work on the task the caller owns with affected targets inside it, replacing only its own question)\n"
    );
    if commander {
        reply.push_str("For unfinished work link the task with in_reply_to. For a deferred check use ac workspace reply --promise {thread} SOURCE YYYY-MM-DDTHH:MM:SSZ 'TEXT'.\n");
    }
    reply
}

pub fn batch(
    heading: &str,
    thread: &str,
    commander: bool,
    connected: bool,
    reserve: u64,
    entries: &[Entry],
) -> (usize, String) {
    let compose = |batch: &[Entry], waits| {
        let footer = reply(thread, commander, connected, waits);
        let held = reserve + footer.len() as u64;
        let size = heading.len() as u64 + held;
        let blocks: Vec<_> = batch.iter().map(|e| block(size, e)).collect();
        let (count, body) = text(heading.to_owned(), &blocks, held);
        (count, body + &footer)
    };
    let waits = entries.iter().take_while(|e| e.wait_notice).count();
    let (count, body) = compose(entries, waits == entries.len());
    if !connected && count > 0 && count <= waits && waits < entries.len() {
        return compose(&entries[..count], true);
    }
    (count, body)
}

fn block(heading: u64, entry: &Entry) -> String {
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
    if generated::oversize(heading, (head.len() + quoted.len()) as u64) {
        return format!(
            "{head}> [{} bytes, too long to type; read message {id} with ac workspace show]\n",
            entry.body.len()
        );
    }
    head + &quoted
}

fn text(heading: String, blocks: &[String], reserve: u64) -> (usize, String) {
    let sizes: Vec<u64> = blocks.iter().map(|block| block.len() as u64).collect();
    let count = generated::selected(heading.len() as u64 + reserve, &sizes) as usize;
    (count, heading + &blocks[..count].concat())
}

#[cfg(test)]
mod tests;
